pub const ALL_PERMISSION_CODES: [&str; 38] = [
    "tenant:profile:view",
    "tenant:profile:update",
    "rbac:permission:view",
    "rbac:role:view",
    "rbac:role:create",
    "rbac:role:update",
    "rbac:role:delete",
    "rbac:role_permission:assign",
    "rbac:role_permission:revoke",
    "rbac:user:view",
    "rbac:user:create",
    "rbac:user:update",
    "rbac:user:delete",
    "rbac:user_role:assign",
    "rbac:user_role:revoke",
    "inventory:product:view",
    "inventory:product:create",
    "inventory:product:update",
    "inventory:product:delete",
    "inventory:warehouse:view",
    "inventory:warehouse:create",
    "inventory:warehouse:update",
    "inventory:warehouse:delete",
    "inventory:stock:view",
    "inventory:stock:in",
    "inventory:stock:out",
    "inventory:stock:transfer",
    "inventory:stock:adjust",
    "accounting:account:view",
    "accounting:account:create",
    "accounting:account:update",
    "accounting:account:delete",
    "accounting:invoice:view",
    "accounting:invoice:create",
    "accounting:invoice:void",
    "accounting:journal:view",
    "accounting:report:view",
    "audit:log:view",
];

pub const MANAGER_PERMISSION_CODES: [&str; 26] = [
    "tenant:profile:view",
    "rbac:permission:view",
    "rbac:role:view",
    "rbac:user:view",
    "inventory:product:view",
    "inventory:product:create",
    "inventory:product:update",
    "inventory:product:delete",
    "inventory:warehouse:view",
    "inventory:warehouse:create",
    "inventory:warehouse:update",
    "inventory:warehouse:delete",
    "inventory:stock:view",
    "inventory:stock:in",
    "inventory:stock:out",
    "inventory:stock:transfer",
    "inventory:stock:adjust",
    "accounting:account:view",
    "accounting:account:create",
    "accounting:account:update",
    "accounting:invoice:view",
    "accounting:invoice:create",
    "accounting:invoice:void",
    "accounting:journal:view",
    "accounting:report:view",
    "audit:log:view",
];

pub const STAFF_PERMISSION_CODES: [&str; 8] = [
    "inventory:product:view",
    "inventory:warehouse:view",
    "inventory:stock:view",
    "inventory:stock:in",
    "inventory:stock:out",
    "accounting:account:view",
    "accounting:invoice:view",
    "accounting:invoice:create",
];

pub const OWNER_PROTECTED_RBAC_PERMISSIONS: [&str; 13] = [
    "rbac:permission:view",
    "rbac:role:view",
    "rbac:role:create",
    "rbac:role:update",
    "rbac:role:delete",
    "rbac:role_permission:assign",
    "rbac:role_permission:revoke",
    "rbac:user:view",
    "rbac:user:create",
    "rbac:user:update",
    "rbac:user:delete",
    "rbac:user_role:assign",
    "rbac:user_role:revoke",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogs_have_unique_atomic_codes_without_manage() {
        let all: HashSet<&str> = ALL_PERMISSION_CODES.into_iter().collect();
        assert_eq!(all.len(), 38);
        for code in &all {
            assert!(!code.ends_with(":manage"));
            assert_eq!(code.split(':').count(), 3);
        }
        for code in MANAGER_PERMISSION_CODES {
            assert!(all.contains(code));
        }
        for code in STAFF_PERMISSION_CODES {
            assert!(all.contains(code));
        }
        for code in OWNER_PROTECTED_RBAC_PERMISSIONS {
            assert!(all.contains(code));
        }
    }
}
