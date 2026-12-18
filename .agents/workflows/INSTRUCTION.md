# INSTRUCTION.md

Tahapan implementasi **Decoupled Multi-Tenant ERP System**. Referensi konvensi: `.agents/AGENTS.md`. Referensi requirement: `PRD.md`. Referensi kontrak endpoint: `docs/API_CONTRACT.md`.

---

## Tahap 1: Backend Foundation & Multi-Tenancy (Rust + PostgreSQL RLS)

1. Siapkan `docker-compose.yml` di root (`postgres` port `25432`, `redis` port `26379`) untuk opsi terisolasi selain shared Docker lokal (`5432`/`6379`).
2. Inisialisasi proyek Cargo (`backend/`) dengan `axum`, `tower`, `tower-http`, `sqlx`, `redis`, `argon2`, `jsonwebtoken`, dan `validator`.
3. Tulis binary `src/bin/db_init.rs` lintas OS untuk membuat role runtime non-superuser `erp_app_user` (`NOBYPASSRLS`) dari environment variable tanpa password hardcoded di skema SQL.
4. Definisikan migrasi SQL inti (`tenants`, `users`, `roles`, `permissions`, `role_permissions`, `user_roles`, `accounts`), aktifkan `ENABLE/FORCE ROW LEVEL SECURITY` (`USING` + `WITH CHECK`), dan seed katalog 38 permission atomik.
5. Implementasikan extractor `TenantContext` (subdomain header `Host` dengan strip port + fallback kondisional `X-Tenant-Slug` + cache profil tenant di Redis).
6. Implementasikan `TenantTx::begin(&pool, tenant_id)` yang langsung mengeksekusi `SELECT set_config('app.current_tenant_id', $1, true)` secara parameterized.
7. Verifikasi isolasi data lintas tenant melalui integration test `tests/tenant_rls_test.rs`.

---

## Tahap 2: Auth, Atomik Granular RBAC, & Manajemen User Tenant

1. Implementasikan hashing `Argon2id` (`spawn_blocking`), Access JWT 15 menit (validasi `typ` dan `tenant_id`), serta Opaque Refresh Token ter-hash SHA-256 di Redis dengan rotasi dan deteksi reuse.
2. Implementasikan endpoint tenant (`/api/v1/tenant`), registrasi tenant atomik (`POST /api/v1/auth/register` membuat tenant, 3 role sistem `Owner`/`Manager`/`Staff`, `role_permissions`, user `Owner`, dan 4 COA sistem dalam 1 transaksi), login, refresh token (`/api/v1/auth/refresh-token`), logout, dan `/api/v1/auth/me`.
3. Implementasikan evaluator RBAC (`require_all_permissions` / `require_any_permissions`) berbasis Redis cache tanpa `:manage`.
4. Implementasikan endpoint manajemen katalog permission, CRUD role + mutasi `role_permissions` atomik, serta CRUD user tenant + mutasi `user_roles` atomik beserta invalidasi cache dan proteksi `Owner` terakhir.
5. Verifikasi alur autentikasi dan granular RBAC melalui integration test.

---

## Tahap 3: Inventaris & Frontend Dasar

1. Migrasi tabel inventaris (`products`, `warehouses`, `warehouse_stocks`, `stock_movements`) beserta RLS dan indeks B-Tree FK.
2. Implementasikan modul Produk (SKU), Multi-Warehouse (`GET /warehouses/{warehouseId}/stocks` + indikator `isLowStock`), dan Mutasi Stok (`in`, `out`, `transfer`, `adjust`) memakai `FOR UPDATE` berurutan deterministik serta pencatatan `audit_logs`.
3. Inisialisasi proyek Next.js (`frontend/`) pada alokasi port `23000`.
4. Implementasikan subdomain middleware untuk resolusi tenant di frontend.
5. Bangun UI dasar: halaman login, dashboard, daftar produk, daftar gudang.

---

## Tahap 4: Penjualan, Akuntansi Double-Entry, Audit Log, & Integrasi Akhir

1. Migrasi tabel penjualan, buku besar, dan audit (`invoices`, `invoice_items`, `journal_entries`, `journal_lines`, `audit_logs`) beserta RLS dan indeks B-Tree FK.
2. Implementasikan modul Chart of Accounts (CRUD + proteksi akun sistem `1001`/`1002`/`1003`/`4001` serta akun terpakai).
3. Implementasikan modul Invoice Penjualan (`POST /invoices` memotong stok, mencatat `stock_movements`, menulis invoice + item, membuat `journal_entries` double-entry seimbang, dan menulis `audit_logs` dalam satu `TenantTx`; `POST /invoices/{id}/void` mengembalikan stok dan membuat jurnal pembalik; `DELETE /invoices/{id}` soft-delete invoice `voided`).
4. Implementasikan endpoint `GET /journal-entries`, `GET /reports/trial-balance`, dan `GET /audit-logs`.
5. Verifikasi end-to-end seluruh alur backend termasuk konkurensi mutasi stok dan rollback atomik invoice.

---

## Aturan Eksekusi

- Setiap perubahan arsitektur harus diselaraskan ke `PRD.md` dan `docs/API_CONTRACT.md`.
- Commit dilakukan per kelompok perubahan logis sesuai `.agents/AGENTS.md` Bagian 6; push ke remote membutuhkan persetujuan eksplisit pengguna.
