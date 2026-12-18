# ERP SaaS ID Backend

Layanan REST API multi-tenant untuk sistem ERP berbasis Rust (`axum`, `tower`, `tower-http`), PostgreSQL 16 melalui `sqlx`, dan Redis 8.

## Arsitektur Layanan

Isolasi data antar perusahaan dijalankan melalui skema basis data bersama (`shared database, shared table`) dengan kolom `tenant_id` yang dijaga oleh kebijakan `FORCE ROW LEVEL SECURITY` PostgreSQL pada koneksi aplikasi non-superuser `erp_app_user`. Resolusi identitas tenant dibaca dari subdomain header `Host` beserta dukungan header `X-Tenant-Slug` saat akses lokal atau apex, kemudian hasilnya disimpan di Redis.

Lapisan autentikasi memakai hashing `Argon2id`, token akses JWT HS256 berumur 15 menit melalui cookie HTTP-Only atau header `Authorization: Bearer`, serta opaque refresh token 256-bit ter-hash SHA-256 dengan mekanisme rotasi dan deteksi pemakaian ulang. Otorisasi endpoint memeriksa 38 izin atomik berformat `module:resource:action` langsung terhadap cache izin di Redis sehingga pencabutan akses berlaku seketika.

Cakupan modul bisnis yang berjalan mencakup manajemen profil tenant, autentikasi dan RBAC beserta manajemen role serta pengguna, inventaris produk (SKU) dan multi-gudang dengan mutasi stok terkunci deterministik `FOR UPDATE`, penjualan dengan pembuatan jurnal buku besar double-entry secara synchronous, Chart of Accounts, laporan neraca saldo, dan pencatatan jejak audit.

## Prasyarat Runtime

- Toolchain Rust (`rustc` dan `cargo`)
- `sqlx-cli` dengan fitur `postgres`
- PostgreSQL 16 (`127.0.0.1:25432`) dan Redis 8 (`127.0.0.1:26379`) melalui `docker compose up -d` dari root workspace

## Konfigurasi & Menjalankan Lokal

1. Aktifkan Git hook repositori agar proteksi cabang dan pengecekan format berjalan otomatis di Linux, macOS, maupun Windows (Git Bash):

```bash
git config core.hooksPath .githooks
```

2. Salin berkas contoh environment dan isi variabel kredensial pada `.env`:

```bash
cp .env.example .env
```

3. Siapkan role runtime `erp_app_user` (`NOBYPASSRLS`) dan jalankan migrasi skema basis data:

```bash
cargo run --bin db_init
sqlx migrate run --source services/monolith/migrations
```

4. Jalankan server API dari terminal host (default mendengarkan di `127.0.0.1:28080`):

```bash
cargo run
```

## Pemeriksaan & Pengujian

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --lib
cargo test --workspace --test '*' -- --test-threads=1
cargo build --workspace
```

## Referensi Teknis

- Kontrak endpoint REST API, format payload JSON, cookie, dan kode status tersedia pada [docs/API_CONTRACT.md](docs/API_CONTRACT.md).
- Skema relasi entitas basis data serta cakupan RLS tersedia pada [docs/database/ERD.md](docs/database/ERD.md).

## Lisensi

Proyek ini berlisensi MIT.
