# ADR-001: Struktur Cargo Workspace Tunggal dan Monolith Sementara

Tanggal: 2026-12-19
Status: Diterima

## Konteks

Repositori `erp-saas-id/backend` sebelumnya berdiri sebagai satu crate aplikasi tunggal (`Cargo.toml` langsung menunjuk `src/`, `tests/`, dan `migrations/`). Rencana evolusi arsitektur di tingkat workspace mengarahkan layanan ini menuju OpenAPI 3.1, telemetri terdistribusi, API Gateway, NATS JetStream dengan Transactional Outbox, gRPC internal, serta ekstraksi empat layanan domain (`identity-service`, `inventory-service`, `accounting-service`, `audit-service`).

Mempertahankan layout single-crate menyulitkan penambahan biner baru (`api-gateway` maupun layanan domain hasil ekstraksi) serta mencampur dependensi eksternal antar layanan, sedangkan menunda konversi hingga ekstraksi layanan pertama memaksa pemindahan ulang crate telemetri, kontrak OpenAPI, dan worker outbox di kemudian hari.

## Alternatif

1. **Mempertahankan single-crate hingga layanan pertama diekstrak**: Menghemat penataan di awal, tetapi kode OpenAPI, telemetri, dan outbox terlanjur menyatu di dalam crate monolith sehingga sulit dipisahkan ulang.
2. **Membuat seluruh kerangka kosong `crates/shared-*`, `contracts/`, dan lima folder layanan sejak awal**: Menciptakan crate kosong yang belum memiliki konsumen nyata serta memperpanjang waktu evaluasi workspace.
3. **Virtual Cargo Workspace dengan `services/monolith` sementara dan penambahan crate secara bertahap**: Memindahkan crate monolith ke `services/monolith/` lewat `git mv`, menyentralisasi `[workspace.package]`, `[workspace.lints]`, dan `[workspace.dependencies]` pada root `Cargo.toml`, lalu menambah `contracts/` dan `crates/shared-*` sesuai paket kerja masing-masing.

## Keputusan

1. Konversi `erp-saas-id/backend` menjadi virtual Cargo Workspace (`resolver = "3"`) pada `backend/Cargo.toml` dengan anggota awal `members = ["services/monolith"]` dan `default-members = ["services/monolith"]`, yang akan meluas menjadi `crates/*` dan `services/*` saat implementasi OpenAPI, observabilitas, API Gateway, broker pesan, gRPC, dan ekstraksi layanan berlangsung.
2. Pertahankan seluruh aturan keselamatan lint (`unsafe_code = "forbid"`, `unwrap_used = "deny"`, `expect_used = "deny"`) pada tingkat `[workspace.lints]` agar diwarisi otomatis oleh seluruh anggota baru melalui `[lints] workspace = true`.
3. Terapkan `crates/shared-*` secara tipis hanya untuk utilitas lintas layanan (`shared-kernel`, `shared-db`, `shared-http`, `shared-messaging`, `shared-telemetry`, `shared-proto`) tanpa menaruh logika bisnis domain dan tanpa membuat crate kosong sebelum ada penggunaannya.
4. Pusatkan seluruh ADR internal Rust untuk Cargo Workspace dan layanan di dalamnya pada `backend/docs/adr/` memakai prefiks slug layanan saat keputusan bersifat spesifik satu layanan, dilengkapi `services/<nama-layanan>/README.md` untuk panduan operasional lokal tiap biner.
5. Gunakan fallback `resolve_test_redis_url` pada `services/monolith/tests/common/mod.rs` agar pengujian integrasi menghormati `TEST_REDIS_URL`, lalu menurunkan DB `/1` dari `REDIS_URL`, sebelum memakai fallback baku proyek `redis://127.0.0.1:26379/1`.

## Konsekuensi

- Perintah migrasi CLI manual dari root `backend/` memakai `--source services/monolith/migrations`, sedangkan macro `sqlx::migrate!("./migrations")` pada uji integrasi tetap berjalan karena relatif terhadap `CARGO_MANIFEST_DIR`.
- Perintah `cargo fmt`, `cargo clippy`, `cargo test`, dan `cargo build` di root serta Git hook `.githooks/` menggunakan cakupan `--workspace` dan `--all`.
- Paket `services/monolith` dijaga tetap sementara hingga seluruh empat layanan domain terekstrak tuntas dan `api-gateway` mengambil alih penuh jalur `/api/v1`.

## Status Implementasi

Diterima dan diterapkan untuk struktur awal Cargo Workspace dengan `services/monolith/`, penyelarasan `.githooks/`, serta `resolve_test_redis_url`.
