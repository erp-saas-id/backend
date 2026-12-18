# ERP Backend Monolith (Sementara)

Paket `erp-backend` pada `services/monolith/` merupakan layanan modular monolith sementara selama transisi Strangler Fig menuju layanan domain terpisah di dalam Cargo Workspace `backend`.

## Menjalankan Lokal

Pastikan PostgreSQL 16 (`127.0.0.1:25432`) dan Redis 8 (`127.0.0.1:26379`) sudah berjalan dari root workspace, lalu jalankan perintah berikut dari root `backend/`:

```bash
cargo run --bin db_init
sqlx migrate run --source services/monolith/migrations
cargo run
```

Server API mendengarkan secara default pada `127.0.0.1:28080`.

## Referensi Teknis

- Kontrak API REST (`/api/v1`) tersedia pada [API_CONTRACT.md](../../docs/API_CONTRACT.md).
- Skema relasi basis data tersedia pada [ERD.md](../../docs/database/ERD.md).
