use crate::error::AppError;
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};

const DUMMY_PHC_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

pub async fn hash_password(plain: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(plain.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|err| AppError::Internal(format!("password hashing failed: {err}")))
    })
    .await
    .map_err(|err| AppError::Internal(format!("hashing task join failed: {err}")))?
}

pub async fn verify_password(plain: String, stored_hash: String) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&stored_hash)
            .map_err(|err| AppError::Internal(format!("invalid stored password hash: {err}")))?;
        Ok(Argon2::default()
            .verify_password(plain.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|err| AppError::Internal(format!("verify task join failed: {err}")))?
}

pub async fn dummy_verify_password(plain: String) -> Result<(), AppError> {
    let _ = tokio::task::spawn_blocking(move || {
        if let Ok(parsed) = PasswordHash::new(DUMMY_PHC_HASH) {
            let _ = Argon2::default().verify_password(plain.as_bytes(), &parsed);
        }
    })
    .await;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hashes_and_verifies_argon2id_passwords() {
        let hash = hash_password("SecretPass123!".to_string()).await.unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(
            verify_password("SecretPass123!".to_string(), hash.clone())
                .await
                .unwrap()
        );
        assert!(
            !verify_password("WrongPass".to_string(), hash)
                .await
                .unwrap()
        );
        dummy_verify_password("WrongPass".to_string())
            .await
            .unwrap();
    }
}
