# Aturan Standar Rust, Arsitektur Modular, & Basis Data

## 1. Struktur Lapisan & Batas SRP

- Aliran ketergantungan wajib searah: `routes.rs` (Transport) -> `service.rs` (Application) -> `repo.rs` (Infrastructure). Kueri SQL dan manajemen transaksi dilarang berada di `routes.rs` maupun `service.rs`.
- Batas baris berkas: `routes.rs` maksimal 350 baris, `service.rs` maksimal 450 baris, `repo.rs` maksimal 500 baris, dan setiap fungsi maksimal 50 baris.
- Dependensi internal disuntikkan sebagai struct atau fungsi konkret tanpa trait 1:1 tiruan.
- Kode produksi dilarang memakai `unsafe`, `.unwrap()`, atau `.expect()`; propagasi galat memakai `?` dan `AppError`.

## 2. Basis Data PostgreSQL, RLS, & Konkurensi

- Dilarang memakai `SELECT *` pada kueri aplikasi; sebutkan seluruh kolom eksplisit dan gunakan query terketik `sqlx::query_as`.
- Seluruh operasi data milik tenant wajib membuka transaksi lewat `TenantTx::begin(&pool, tenant_id)` yang langsung mengeksekusi parameterized `SELECT set_config('app.current_tenant_id', $1, true)`.
- Koneksi aplikasi runtime wajib menggunakan role non-superuser `erp_app_user` (`NOBYPASSRLS`) yang dibuat melalui `src/bin/db_init.rs` tanpa menyimpan password di berkas migrasi SQL.
- Setiap kolom Foreign Key wajib memiliki indeks B-Tree eksplisit, tipe waktu wajib `TIMESTAMPTZ`, nominal uang wajib `BIGINT` satuan terkecil dengan `CHECK`, dan kolom boolean wajib `NOT NULL`.
- Mutasi multi-baris pada `warehouse_stocks` wajib mengurutkan kunci `(warehouse_id ASC, product_id ASC)` sebelum `SELECT ... FOR UPDATE` untuk mencegah deadlock.

## 3. Portabilitas Lintas OS

- Utilitas CLI proyek ditulis dalam Rust murni (`src/bin/`) atau POSIX `sh` murni tanpa bergantung pada biner shell spesifik distro maupun path absolut.
- Jangan jalankan `cargo run` sebagai proses latar belakang otomatis kecuali diminta tertulis; pengujian memakai `cargo test` dan database uji terpisah.
