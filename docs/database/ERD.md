# Entity Relationship Diagram (ERD)

Skema basis data PostgreSQL 16 terdiri atas 16 tabel: dua tabel global (`tenants` dan `permissions`) serta 14 tabel spesifik tenant yang mengaktifkan `ENABLE ROW LEVEL SECURITY` dan `FORCE ROW LEVEL SECURITY` (`USING` dan `WITH CHECK` berbasis `app.current_tenant_id`).

## Diagram Relasi Entitas

```mermaid
erDiagram
    tenants ||--o{ users : memiliki
    tenants ||--o{ roles : memiliki
    tenants ||--o{ role_permissions : mengisolasi
    tenants ||--o{ user_roles : mengisolasi
    tenants ||--o{ accounts : memiliki
    tenants ||--o{ products : memiliki
    tenants ||--o{ warehouses : memiliki
    tenants ||--o{ warehouse_stocks : mengisolasi
    tenants ||--o{ stock_movements : mengisolasi
    tenants ||--o{ invoices : memiliki
    tenants ||--o{ invoice_items : mengisolasi
    tenants ||--o{ journal_entries : memiliki
    tenants ||--o{ journal_lines : mengisolasi
    tenants ||--o{ audit_logs : mencatat

    roles ||--o{ role_permissions : diberi
    permissions ||--o{ role_permissions : dipetakan
    users ||--o{ user_roles : memegang
    roles ||--o{ user_roles : ditugaskan

    products ||--o{ warehouse_stocks : disimpan
    warehouses ||--o{ warehouse_stocks : menampung
    products ||--o{ stock_movements : dimutasi
    warehouses ||--o{ stock_movements : sumber_atau_tujuan
    users ||--o{ stock_movements : mencatat

    invoices ||--o{ invoice_items : memuat
    products ||--o{ invoice_items : dijual
    warehouses ||--o{ invoice_items : sumber_pengeluaran
    users ||--o{ invoices : menerbitkan

    journal_entries ||--o{ journal_lines : memuat
    accounts ||--o{ journal_lines : dibukukan
    users ||--o{ journal_entries : mencatat
    users ||--o{ audit_logs : aktor

    tenants {
        uuid id PK
        varchar name
        varchar slug UK
        boolean is_active
        timestamptz created_at
        timestamptz updated_at
    }

    users {
        uuid id PK
        uuid tenant_id FK
        varchar email
        text password_hash
        varchar name
        boolean is_active
        timestamptz created_at
        timestamptz updated_at
    }

    roles {
        uuid id PK
        uuid tenant_id FK
        varchar name
        varchar description
        boolean is_system
        timestamptz created_at
        timestamptz updated_at
    }

    permissions {
        uuid id PK
        varchar code UK
        varchar module
        varchar resource
        varchar action
        varchar description
        timestamptz created_at
    }

    role_permissions {
        uuid role_id PK,FK
        uuid permission_id PK,FK
        uuid tenant_id FK
        timestamptz created_at
    }

    user_roles {
        uuid user_id PK,FK
        uuid role_id PK,FK
        uuid tenant_id FK
        timestamptz created_at
    }

    accounts {
        uuid id PK
        uuid tenant_id FK
        varchar code
        varchar name
        varchar account_type
        boolean is_system
        boolean is_active
        timestamptz created_at
        timestamptz updated_at
    }

    products {
        uuid id PK
        uuid tenant_id FK
        varchar sku
        varchar name
        text description
        bigint purchase_price
        bigint selling_price
        integer min_stock
        boolean is_active
        timestamptz created_at
        timestamptz updated_at
    }

    warehouses {
        uuid id PK
        uuid tenant_id FK
        varchar code
        varchar name
        text address
        boolean is_active
        timestamptz created_at
        timestamptz updated_at
    }

    warehouse_stocks {
        uuid id PK
        uuid tenant_id FK
        uuid warehouse_id FK
        uuid product_id FK
        integer quantity
        timestamptz updated_at
    }

    stock_movements {
        uuid id PK
        uuid tenant_id FK
        uuid product_id FK
        uuid source_warehouse_id FK
        uuid target_warehouse_id FK
        varchar movement_type
        integer quantity_delta
        varchar reference_type
        uuid reference_id
        text notes
        uuid created_by FK
        timestamptz created_at
        timestamptz deleted_at
    }

    invoices {
        uuid id PK
        uuid tenant_id FK
        varchar invoice_number
        varchar customer_name
        varchar payment_method
        varchar status
        bigint total_amount
        text notes
        timestamptz issued_at
        timestamptz voided_at
        uuid created_by FK
        timestamptz created_at
        timestamptz updated_at
        timestamptz deleted_at
    }

    invoice_items {
        uuid id PK
        uuid tenant_id FK
        uuid invoice_id FK
        uuid product_id FK
        uuid warehouse_id FK
        integer quantity
        bigint unit_price
        bigint subtotal
        timestamptz created_at
    }

    journal_entries {
        uuid id PK
        uuid tenant_id FK
        varchar entry_number
        varchar reference_type
        uuid reference_id
        text description
        timestamptz entry_date
        uuid created_by FK
        timestamptz created_at
        timestamptz deleted_at
    }

    journal_lines {
        uuid id PK
        uuid tenant_id FK
        uuid journal_entry_id FK
        uuid account_id FK
        bigint debit
        bigint credit
        varchar description
        timestamptz created_at
    }

    audit_logs {
        uuid id PK
        uuid tenant_id FK
        uuid actor_id FK
        varchar entity_type
        uuid entity_id
        varchar action
        varchar request_id
        jsonb metadata
        timestamptz created_at
    }
```

## Ringkasan Isolasi, Indeks, dan Invarian

| Kelompok Tabel | Cakupan RLS | Indeks & Batasan Utama |
| :--- | :--- | :--- |
| Global (`tenants`, `permissions`) | Non-RLS (referensi publik aplikasi) | `uq_tenants_slug`, `uq_permissions_code`, indeks komposit `(module, resource, action)` |
| Inti Auth & RBAC (`users`, `roles`, `role_permissions`, `user_roles`, `accounts`) | `FORCE RLS` (`USING` + `WITH CHECK`) | Indeks B-Tree pada seluruh FK, `uq_users_tenant_email`, `uq_roles_tenant_name`, `uq_accounts_tenant_code` |
| Inventaris & Audit (`products`, `warehouses`, `warehouse_stocks`, `stock_movements`, `audit_logs`) | `FORCE RLS` (`USING` + `WITH CHECK`) | Indeks B-Tree pada seluruh FK, `uq_products_tenant_sku`, `uq_warehouses_tenant_code`, `uq_warehouse_stocks_tenant_wh_prod`, `CHECK (quantity >= 0)`, indeks parsial `WHERE deleted_at IS NULL` |
| Penjualan & Buku Besar (`invoices`, `invoice_items`, `journal_entries`, `journal_lines`) | `FORCE RLS` (`USING` + `WITH CHECK`) | Indeks B-Tree pada seluruh FK, `uq_invoices_tenant_number`, `uq_journal_entries_tenant_number`, `CHECK` sisi tunggal debit/kredit, indeks parsial `WHERE deleted_at IS NULL` |
