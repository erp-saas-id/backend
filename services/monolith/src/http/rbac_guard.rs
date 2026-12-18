use crate::{error::AppError, http::AuthUser};
use std::collections::HashSet;

pub fn require_all_permissions(user: &AuthUser, required: &[&str]) -> Result<(), AppError> {
    if has_all_permissions(&user.permissions, required) {
        return Ok(());
    }
    Err(AppError::Forbidden(
        "Izin akses tidak mencukupi untuk operasi ini.".to_string(),
    ))
}

pub fn require_any_permissions(user: &AuthUser, required: &[&str]) -> Result<(), AppError> {
    if has_any_permission(&user.permissions, required) {
        return Ok(());
    }
    Err(AppError::Forbidden(
        "Izin akses tidak mencukupi untuk operasi ini.".to_string(),
    ))
}

pub fn has_all_permissions(held: &HashSet<String>, required: &[&str]) -> bool {
    required.iter().all(|perm| held.contains(*perm))
}

pub fn has_any_permission(held: &HashSet<String>, required: &[&str]) -> bool {
    required.iter().any(|perm| held.contains(*perm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_and_versus_any_permissions() {
        let held = HashSet::from([
            "rbac:role_permission:assign".to_string(),
            "inventory:stock:in".to_string(),
        ]);

        assert!(has_all_permissions(&held, &["rbac:role_permission:assign"]));
        assert!(!has_all_permissions(
            &held,
            &["rbac:role_permission:assign", "rbac:role_permission:revoke"]
        ));
        assert!(has_any_permission(
            &held,
            &["inventory:stock:in", "inventory:stock:out"]
        ));
        assert!(!has_any_permission(
            &held,
            &["inventory:stock:out", "accounting:invoice:void"]
        ));
    }
}
