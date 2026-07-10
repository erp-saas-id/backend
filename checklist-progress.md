# Checklist Progress — Decoupled Multi-Tenant ERP System

## 🟩 Fase 1 — Backend Foundation & Multi-Tenancy (Selesai)

- [x] Inisialisasi project NestJS (`backend/`)
- [x] Setup `docker-compose.yml` di root dengan service `postgres` dan `redis`
- [x] Setup Prisma dan mendefinisikan schema awal (`tenants`, `users`, `roles`, `permissions`, `role_permissions`, `user_roles`, `accounts`)
- [x] Terapkan PostgreSQL Row-Level Security (RLS) policy pada tabel terkait tenant
- [x] Implementasi middleware resolusi tenant dari subdomain request
- [x] Implementasi `AsyncLocalStorage` untuk penyimpanan `tenant_id` per request
- [x] Implementasi Prisma Client Extension untuk `SET LOCAL app.current_tenant_id` per transaksi
- [x] Verifikasi isolasi data (E2E Test)

## 🟩 Fase 2 — Auth & RBAC (Selesai)

- [x] Modul registrasi tenant baru (pembuatan tenant, default role `Owner`, seed default Chart of Accounts)
- [x] Modul login (JWT via HTTP-Only Cookie + refresh token di Redis)
- [x] Modul logout (revocation refresh token di Redis)
- [x] Implementasi guard `@Roles()` dan `@Permissions()`
- [x] Implementasi caching profil tenant di Redis (dan invalidasi)
- [x] Standarisasi response sesuai `docs/API_CONTRACT.md`
- [x] Verifikasi Auth & RBAC (E2E Test)

## 🟥 Fase 3 — Inventaris & Frontend Dasar (Belum Mulai)

- [ ] Modul Produk (SKU) (CRUD, harga beli, harga jual, stok minimum)
- [ ] Modul Multi-Warehouse (CRUD gudang, stok per produk per gudang)
- [ ] Modul Mutasi Stok (transaksi atomik + row lock `SELECT ... FOR UPDATE` pada mutasi masuk/keluar/pindah)
- [ ] Inisialisasi project Next.js (`frontend/`)
- [ ] Implementasi subdomain middleware untuk resolusi tenant di frontend
- [ ] UI dasar: Halaman login, dashboard, daftar produk, daftar gudang

## 🟥 Fase 4 — Penjualan, Akuntansi, Integrasi Akhir (Belum Mulai)

- [ ] Modul Invoice Penjualan
- [ ] Otomatisasi jurnal akuntansi secara synchronous (dalam transaksi database yang sama dengan invoice)
- [ ] Modul Chart of Accounts (tambah/ubah akun manual oleh Owner/Manager)
- [ ] Standarisasi error response & Audit Log (`audit_log` table, soft-delete transaksional)
- [ ] Verifikasi E2E flow lengkap
