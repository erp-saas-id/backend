use axum::{
    Json,
    extract::{
        FromRequest, FromRequestParts, Path, Query, Request,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;
use validator::{Validate, ValidationErrors, ValidationErrorsKind};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEnvelope {
    pub success: bool,
    pub message: String,
    pub errors: Option<Vec<FieldError>>,
    pub timestamp: String,
    pub path: String,
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("Validation failed")]
    Validation(Vec<FieldError>),
    #[error("Internal server error")]
    Internal(String),
}

impl AppError {
    pub fn from_validation(errors: ValidationErrors) -> Self {
        let mut items = Vec::new();
        collect_validation_errors("", &errors, &mut items);
        items.sort_by(|a, b| a.field.cmp(&b.field).then(a.message.cmp(&b.message)));
        Self::Validation(items)
    }

    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let (message, errors) = match self {
            Self::Validation(items) => ("Validation failed".to_string(), Some(items)),
            Self::Internal(detail) => {
                tracing::error!(error_detail = %detail, "internal server error");
                ("Internal server error".to_string(), None)
            }
            other => (other.to_string(), None),
        };

        let body = ErrorEnvelope {
            success: false,
            message,
            errors,
            timestamp: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            path: String::new(),
        };
        (status, Json(body)).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            sqlx::Error::RowNotFound => Self::NotFound("Resource tidak ditemukan.".to_string()),
            sqlx::Error::Database(db_err) => match db_err.code().as_deref() {
                Some("23505") => {
                    Self::Conflict("Data sudah terdaftar dan melanggar batasan unik.".to_string())
                }
                Some("23503") => {
                    Self::Conflict("Data masih terikat dengan referensi lain.".to_string())
                }
                Some("23514") => {
                    Self::BadRequest("Masukan melanggar aturan integritas data.".to_string())
                }
                Some("42501") => {
                    Self::Forbidden("Operasi ditolak oleh kebijakan isolasi data.".to_string())
                }
                _ => Self::Internal(err.to_string()),
            },
            _ => Self::Internal(err.to_string()),
        }
    }
}

impl From<redis::RedisError> for AppError {
    fn from(err: redis::RedisError) -> Self {
        Self::Internal(format!("redis error: {err}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::Internal(format!("json serialization error: {err}"))
    }
}

pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    T: DeserializeOwned + Validate,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) =
            Json::<T>::from_request(req, state)
                .await
                .map_err(|err: JsonRejection| {
                    AppError::BadRequest(format!("Payload JSON tidak valid: {}", err.body_text()))
                })?;
        value.validate().map_err(AppError::from_validation)?;
        Ok(Self(value))
    }
}

pub struct ValidatedQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ValidatedQuery<T>
where
    T: DeserializeOwned + Validate,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(value) =
            Query::<T>::from_request_parts(parts, state)
                .await
                .map_err(|err: QueryRejection| {
                    AppError::BadRequest(format!(
                        "Parameter query tidak valid: {}",
                        err.body_text()
                    ))
                })?;
        value.validate().map_err(AppError::from_validation)?;
        Ok(Self(value))
    }
}

pub struct ApiPath<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(value) =
            Path::<T>::from_request_parts(parts, state)
                .await
                .map_err(|err: PathRejection| {
                    AppError::BadRequest(format!("Parameter path tidak valid: {}", err.body_text()))
                })?;
        Ok(Self(value))
    }
}

pub fn collect_validation_errors(
    prefix: &str,
    errors: &ValidationErrors,
    out: &mut Vec<FieldError>,
) {
    for (field, kind) in errors.errors() {
        let camel = to_camel_case(field.as_ref());
        let full_field = if prefix.is_empty() {
            camel
        } else {
            format!("{prefix}.{camel}")
        };
        match kind {
            ValidationErrorsKind::Field(errs) => {
                for err in errs {
                    let message = err
                        .message
                        .as_ref()
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| format!("{full_field} is invalid"));
                    out.push(FieldError {
                        field: full_field.clone(),
                        message,
                    });
                }
            }
            ValidationErrorsKind::Struct(nested) => {
                collect_validation_errors(&full_field, nested, out);
            }
            ValidationErrorsKind::List(map) => {
                for (idx, nested) in map {
                    let item_prefix = format!("{full_field}[{idx}]");
                    collect_validation_errors(&item_prefix, nested, out);
                }
            }
        }
    }
}

pub fn to_camel_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut upper_next = false;
    for ch in input.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use validator::Validate;

    #[derive(Debug, Validate)]
    struct SampleInput {
        #[validate(email(message = "adminEmail must be a valid email"))]
        admin_email: String,
        #[validate(length(min = 8, message = "adminPassword must be at least 8 characters"))]
        admin_password: String,
    }

    #[test]
    fn converts_validation_errors_to_camel_case_sorted() {
        let payload = SampleInput {
            admin_email: "bukan-email".to_string(),
            admin_password: "123".to_string(),
        };
        let err = AppError::from_validation(payload.validate().unwrap_err());
        match err {
            AppError::Validation(items) => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].field, "adminEmail");
                assert_eq!(items[1].field, "adminPassword");
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }
}
