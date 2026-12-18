# ERP SaaS ID Backend

Layanan REST API multi-tenant untuk sistem ERP SaaS menggunakan Rust (`axum`, `tower`, `tower-http`), PostgreSQL 16 (Row-Level Security via `sqlx`), dan Redis 8 (`ConnectionManager`).

## Arsitektur Singkat

- **Multi-Tenancy**: shared database dan shared table dengan `tenant_id`, dijaga oleh PostgreSQL `FORCE ROW LEVEL SECURITY` (`USING` dan `WITH CHECK`) memakai role runtime non-superuser `erp_app_user`. Resolusi tenant membaca subdomain header `Host` (dengan fallback kondisional `X-Tenant-Slug` saat akses apex lokal) dan di-cache di Redis.
- **Autentikasi & RBAC**: hashing `Argon2id`, Access JWT 15 menit via HTTP-Only cookie atau `Authorization: Bearer`, Opaque Refresh Token 256-bit terotasi di Redis dengan deteksi reuse, serta 33 permission atomik format `module:resource:action` yang dievaluasi dari Redis cache.
- **Domain Inti**: manajemen Tenant, Autentikasi & RBAC/Users, Inventaris & Multi-Warehouse (mutasi stok atomik `FOR UPDATE`), Penjualan & Buku Besar Double-Entry synchronous, Chart of Accounts, Neraca Saldo, serta Audit Log.

## Prasyarat Runtime

- Rust toolchain (`rustc` & `cargo`)
- `sqlx-cli` dengan fitur `postgres`
- PostgreSQL 16 dan Redis 8 (melalui shared Docker lokal pada `5432`/`6379` atau `docker compose up -d` pada port `25432`/`26379`)

## Konfigurasi & Menjalankan Lokal

1. Salin berkas contoh environment dan isi seluruh variabel kredensial pada `.env`:

```bash
cp .env.example .env
```

2. Buat role runtime non-superuser `erp_app_user` dan jalankan migrasi skema PostgreSQL:

```bash
cargo run --bin db_init
sqlx migrate run
```

3. Jalankan server API dari terminal (default mendengarkan di `127.0.0.1:28080`):

```bash
cargo run
```

## Pemeriksaan & Pengujian

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --lib
cargo test --test '*' -- --test-threads=1
cargo build
```

## Dokumentasi API

Kontrak lengkap format JSON, status kode HTTP, cookie, dan daftar endpoint `/api/v1` tersedia di [docs/API_CONTRACT.md](docs/API_CONTRACT.md).

## Lisensi

Proyek ini berlisensi MIT.
