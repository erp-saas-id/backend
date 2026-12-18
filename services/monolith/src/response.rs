use crate::error::{AppError, FieldError};
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use validator::Validate;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse<T: Serialize> {
    pub success: bool,
    pub data: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(data: T) -> (StatusCode, Json<Self>) {
        (
            StatusCode::OK,
            Json(Self {
                success: true,
                data,
                message: None,
            }),
        )
    }

    pub fn ok_with_message(data: T, message: impl Into<String>) -> (StatusCode, Json<Self>) {
        (
            StatusCode::OK,
            Json(Self {
                success: true,
                data,
                message: Some(message.into()),
            }),
        )
    }

    pub fn created(data: T, message: impl Into<String>) -> (StatusCode, Json<Self>) {
        (
            StatusCode::CREATED,
            Json(Self {
                success: true,
                data,
                message: Some(message.into()),
            }),
        )
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (StatusCode::OK, Json(self)).into_response()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationMeta {
    pub page: i64,
    pub limit: i64,
    pub total: i64,
    pub total_pages: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginatedResponse<T: Serialize> {
    pub success: bool,
    pub data: Vec<T>,
    pub meta: PaginationMeta,
}

impl<T: Serialize> PaginatedResponse<T> {
    pub fn ok(data: Vec<T>, page: i64, limit: i64, total: i64) -> (StatusCode, Json<Self>) {
        let total_pages = if total <= 0 {
            0
        } else {
            (total + limit - 1) / limit
        };
        (
            StatusCode::OK,
            Json(Self {
                success: true,
                data,
                meta: PaginationMeta {
                    page,
                    limit,
                    total,
                    total_pages,
                },
            }),
        )
    }
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct PaginationQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
}

impl PaginationQuery {
    pub fn resolve(&self) -> Result<(i64, i64, i64), AppError> {
        let page = self.page.unwrap_or(1);
        let limit = self.limit.unwrap_or(20);
        let mut errors = Vec::new();
        if page < 1 {
            errors.push(FieldError {
                field: "page".to_string(),
                message: "page must be at least 1".to_string(),
            });
        }
        if !(1..=100).contains(&limit) {
            errors.push(FieldError {
                field: "limit".to_string(),
                message: "limit must be between 1 and 100".to_string(),
            });
        }
        if !errors.is_empty() {
            return Err(AppError::Validation(errors));
        }
        let offset = (page - 1).saturating_mul(limit);
        Ok((page, limit, offset))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn pagination_defaults_and_bounds() {
        let default = PaginationQuery {
            page: None,
            limit: None,
        };
        assert_eq!(default.resolve().unwrap(), (1, 20, 0));

        let invalid = PaginationQuery {
            page: Some(0),
            limit: Some(101),
        };
        assert!(matches!(invalid.resolve(), Err(AppError::Validation(_))));
    }
}
