# Checklist Progress: Decoupled Multi-Tenant ERP System

## [SELESAI] Tahap 1: Backend Foundation & Multi-Tenancy (Rust + PostgreSQL RLS)

- [x] Inisialisasi proyek Cargo (`backend/`) dengan Axum, Tower, SQLx, dan Redis
- [x] Setup `docker-compose.yml` di root dengan service `postgres` (`25432`) dan `redis` (`26379`) berdampingan dengan shared Docker lokal (`5432`/`6379`)
- [x] Setup migrasi SQLx dan definisi skema inti (`tenants`, `users`, `roles`, `permissions`, `role_permissions`, `user_roles`, `accounts`) beserta `db_init` lintas OS
- [x] Terapkan PostgreSQL `FORCE ROW LEVEL SECURITY` (`USING` dan `WITH CHECK`) pada seluruh tabel terkait tenant
- [x] Implementasi extractor `TenantContext` dari subdomain header `Host` (strip port) dan fallback kondisional `X-Tenant-Slug`
- [x] Implementasi `TenantTx` eksplisit untuk menjalankan `SELECT set_config('app.current_tenant_id', $1, true)` per transaksi
- [x] Verifikasi isolasi data lintas tenant melalui integration test

## [SELESAI] Tahap 2: Auth, Atomik Granular RBAC, & Manajemen User Tenant

- [x] Modul registrasi tenant baru atomik (tenant, 3 role sistem `Owner`/`Manager`/`Staff`, 38 permission atomik, user `Owner`, dan 4 akun COA bawaan)
- [x] Modul login (`Argon2id`, Access JWT via HTTP-Only cookie + Bearer fallback, Opaque Refresh Token ter-hash di Redis)
- [x] Modul refresh token (`/api/v1/auth/refresh-token`) dengan rotasi dan deteksi pemakaian ulang, logout, dan profil `/api/v1/auth/me`
- [x] Implementasi evaluator RBAC granular (`module:resource:action`, tanpa `:manage`, logika `AND`)
- [x] Implementasi cache profil tenant dan permission user di Redis beserta invalidasi langsung
- [x] Endpoint manajemen profil tenant, katalog permission, CRUD role + permission, serta CRUD user + proteksi `Owner` terakhir
- [x] Standarisasi response sesuai `docs/API_CONTRACT.md` serta verifikasi Auth & RBAC

## [PARSIAL: BACKEND SELESAI] Tahap 3: Inventaris & Frontend Dasar

- [x] Modul Produk (SKU) (CRUD, harga beli/jual integer, stok minimum, proteksi hapus)
- [x] Modul Multi-Warehouse (CRUD gudang, stok per produk per gudang, indikator `isLowStock`)
- [x] Modul Mutasi Stok (transaksi atomik + row lock deterministik `FOR UPDATE`, uji konkurensi & transfer paralel, soft-delete manual)
- [ ] Inisialisasi proyek Next.js (`frontend/` pada port `23000`)
- [ ] Implementasi subdomain middleware untuk resolusi tenant di frontend
- [ ] UI dasar: halaman login, dashboard, daftar produk, daftar gudang

## [SELESAI BACKEND] Tahap 4: Penjualan, Akuntansi Double-Entry, & Audit Log

- [x] Modul Chart of Accounts (CRUD akun manual oleh Owner/Manager + proteksi akun sistem & akun terpakai)
- [x] Modul Invoice Penjualan (`cash`/`credit`, potong stok atomik, pembatalan `void`, soft-delete `voided`)
- [x] Otomatisasi jurnal akuntansi double-entry secara synchronous dalam satu transaksi bersama invoice
- [x] Modul Daftar Jurnal & Laporan Neraca Saldo (`GET /api/v1/journal-entries`, `GET /api/v1/reports/trial-balance`)
- [x] Standarisasi error response & Audit Log (`audit_logs`, soft-delete transaksional) di seluruh modul backend
- [x] Verifikasi E2E alur backend lengkap (registrasi tenant, login, COA, inventaris, invoice, jurnal otomatis, neraca saldo, audit log)
