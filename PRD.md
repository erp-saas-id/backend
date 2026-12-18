# Product Requirement Document (PRD)

## Projek: Decoupled Multi-Tenant ERP System

---

## 1. Ringkasan Projek

Sistem ERP berbasis Software-as-a-Service (SaaS) multi-tenant yang melayani banyak perusahaan dari satu instance layanan backend dan frontend. Data setiap perusahaan diisolasi pada tingkat baris oleh PostgreSQL Row-Level Security (RLS). Cakupan domain meliputi manajemen tenant, autentikasi dan RBAC atomik granular, inventaris multi-gudang, serta penjualan dengan pencatatan buku besar double-entry otomatis dan jejak audit.

---

## 2. Spesifikasi Teknologi

| Layer | Teknologi |
| :--- | :--- |
| Backend API | Rust (`axum`, `tower`, `tower-http`) |
| Database | PostgreSQL 16 dengan Row-Level Security |
| Lapisan Akses DB & Migrasi | `sqlx` (query terketik dan migrasi SQL) |
| Cache & Token Store | Redis 8 (`redis` async `ConnectionManager`) |
| Password Hashing & Token | `argon2` (`Argon2id`), JWT HS256 (`jsonwebtoken`), Opaque Refresh Token (SHA-256) |
| Frontend | Next.js (App Router, TypeScript) |
| UI | Tailwind CSS, Shadcn/ui |
| State Management | Zustand |
| Komunikasi | REST API (`/api/v1`), JWT via HTTP-Only Cookie + fallback Bearer |

---

## 3. Arsitektur Multi-Tenancy

Sistem menerapkan strategi Shared Database, Shared Table dengan kolom `tenant_id` dan PostgreSQL Row-Level Security pada 14 tabel spesifik tenant (`users`, `roles`, `role_permissions`, `user_roles`, `accounts`, `products`, `warehouses`, `warehouse_stocks`, `stock_movements`, `audit_logs`, `invoices`, `invoice_items`, `journal_entries`, `journal_lines`), serta dua tabel global (`tenants` dan `permissions`).

Ketentuan isolasi:

- Setiap tabel milik tenant wajib memiliki kolom `tenant_id` yang merujuk ke `tenants(id)` dengan indeks B-Tree eksplisit pada seluruh kolom foreign key.
- Ke-14 tabel milik tenant mengaktifkan `ENABLE ROW LEVEL SECURITY` dan `FORCE ROW LEVEL SECURITY` dengan policy `USING` serta `WITH CHECK` berbasis `NULLIF(current_setting('app.current_tenant_id', true), '')::uuid`.
- Koneksi aplikasi runtime menggunakan role non-superuser `erp_app_user` (`NOBYPASSRLS`) yang dibentuk melalui utilitas lintas OS `db_init` berparameter environment tanpa menyimpan password di berkas migrasi SQL.
- Identitas tenant diresolusi oleh extractor `TenantContext` dari subdomain header `Host` (mengabaikan suffix port) dan fallback kondisional header `X-Tenant-Slug` saat akses melalui apex atau `localhost` ketika `TRUST_TENANT_HEADER=true`.
- Nilai `tenant_id` dioper secara eksplisit ke lapisan service dan repository, bukan melalui state implisit thread-local. Setiap operasi basis data tenant dibuka lewat `TenantTx::begin(&pool, tenant_id)` yang mengeksekusi `SELECT set_config('app.current_tenant_id', $1, true)` secara parameterized pada transaksi yang sama.
- Tenant baru tidak membuat skema baru, melainkan menyisipkan baris pada tabel `tenants` beserta seed role sistem dan Chart of Accounts bawaan dalam satu transaksi atomik.

---

## 4. Kebutuhan Fungsional

### Modul 1: Manajemen Tenant, Autentikasi, & RBAC Atomik Granular

Registrasi tenant baru membuat baris pada `tenants`, tiga role sistem bawaan (`Owner`, `Manager`, `Staff`) beserta pemetaan izin masing-masing, pengguna pertama dengan role `Owner`, serta empat akun dasar Chart of Accounts (`1001` Kas, `1002` Piutang Usaha, `1003` Persediaan, `4001` Pendapatan) dalam satu transaksi atomik.

Katalog permission global memakai format `module:resource:action` tanpa aksi payung `:manage`. Seluruh 38 aksi ditulis eksplisit (`view`, `create`, `update`, `delete`, serta aksi domain diskrit seperti `in`, `out`, `transfer`, `adjust`, `void`, `assign`, `revoke`). Evaluasi izin menggunakan logika default `AND` terhadap himpunan izin efektif di cache Redis (`rbac:user_perms:{tenant_id}:{user_id}`) dengan fallback query `TenantTx` ke PostgreSQL, sehingga pencabutan izin langsung berlaku setelah invalidasi cache. Layanan juga menyediakan endpoint CRUD role tenant, pengaturan permission role secara atomik, CRUD pengguna tenant, serta pengaturan role pengguna dengan proteksi terhadap penghapusan atau pelepasan `Owner` aktif terakhir maupun role sistem `Owner`.

Alur autentikasi menggunakan hashing `Argon2id` pada thread pool blocking terpisah (`spawn_blocking`). Login menerbitkan Access JWT berumur 15 menit (klaim `sub`, `tenant_id`, `typ: "access"`, `jti`, `exp`) dan Opaque Refresh Token 256-bit ter-hash SHA-256 di Redis. Kedua token dikirim melalui cookie HTTP-Only (`access_token` dan `refresh_token`), dengan fallback header `Authorization: Bearer` untuk Access JWT. Setiap Access JWT wajib cocok dengan `claims.tenant_id == resolved_tenant.id`. Pembaruan sesi melalui `/api/v1/auth/refresh-token` melakukan rotasi token dan langsung mencabut seluruh family sesi di Redis apabila token lama dipakai ulang, sementara logout mencabut family terkait dan membersihkan cookie.

### Modul 2: Manajemen Inventaris & Gudang

Manajemen Produk (SKU) menyediakan operasi CRUD dengan kode SKU unik per tenant, harga beli dan harga jual dalam satuan integer mata uang terkecil (`BIGINT`), serta batas stok minimum (`min_stock`). Penghapusan produk ditolak apabila masih terdapat stok positif atau riwayat transaksi terkait.

Dukungan Multi-Warehouse menyediakan operasi CRUD gudang serta pencatatan stok per pasangan `(gudang, produk)` pada `warehouse_stocks`, dilengkapi penanda `isLowStock` ketika jumlah stok kurang dari atau sama dengan `min_stock`. Mutasi stok (`in`, `out`, `transfer`, `adjust`) menjaga izin atomik per jenis mutasi pada `stock_movements` dan mengunci baris stok dengan `SELECT ... FOR UPDATE` dalam urutan deterministik `(warehouse_id ASC, product_id ASC)` guna menghindari race condition maupun deadlock saat transaksi transfer paralel. Mutasi manual dapat dihapus lunak dengan pembalikan stok atomik selama tidak memicu stok negatif.

### Modul 3: Penjualan & Otomatisasi Buku Besar (Double-Entry Ledger)

Chart of Accounts menyediakan empat akun sistem bawaan (`1001`, `1002`, `1003`, `4001`) sejak pendaftaran tenant dan melarang perubahan kode maupun penghapusannya. Pemilik atau manajer berizin dapat menambah, mengubah, dan menghapus akun non-sistem yang belum dipakai pada jurnal.

Pembuatan invoice penjualan mencatat header invoice beserta rincian item dari gudang tertentu dengan metode pembayaran `cash` atau `credit`. Dalam satu `TenantTx` synchronous yang sama, pembuatan invoice memotong stok gudang (`FOR UPDATE`), menulis catatan `stock_movements` (`out`), menyisipkan `invoices` dan `invoice_items`, membuat entri `journal_entries` beserta baris `journal_lines` seimbang (Debit `1001` Kas atau `1002` Piutang Usaha, Kredit `4001` Pendapatan), serta menyimpan entri `audit_logs`. Apabila stok tidak mencukupi, seluruh transaksi dibatalkan sekaligus. Pembatalan invoice (`void`) mengembalikan stok gudang dan membuat jurnal pembalik seimbang secara atomik, sementara invoice berstatus `voided` dapat dihapus lunak (`deleted_at`). Laporan Neraca Saldo (`trial-balance`) mengagregasi debit dan kredit per akun serta memverifikasi keseimbangan total.

---

## 5. Kebutuhan Non-Fungsional

Resolusi tenant membaca subdomain header `Host` (strip port, pola `{slug}.domain.com` atau `{slug}.localhost`). Saat akses berasal dari host apex atau `localhost` dengan `TRUST_TENANT_HEADER=true`, backend menerima header `X-Tenant-Slug`. Apabila subdomain `Host` dan `X-Tenant-Slug` hadir dengan nilai berbeda, permintaan ditolak dengan kode `400`.

Keamanan lintas domain dikonfigurasi melalui CORS yang menerima pola origin subdomain terdaftar (`*.domain.com` dan `*.localhost`) beserta `allow_credentials(true)`. Redis menyimpan cache profil tenant (`tenant:slug:{slug}`), himpunan permission efektif pengguna, dan metadata refresh token ter-hash, dengan invalidasi seketika saat profil tenant, role, atau pengguna berubah.

Entitas transaksional (`stock_movements`, `invoices`, `journal_entries`) menerapkan soft-delete melalui kolom `deleted_at`. Tabel `audit_logs` merekam `actor_id`, `entity_type`, `entity_id`, `action`, `metadata` (`JSONB`), `request_id`, dan waktu kejadian dalam transaksi yang sama dengan operasi bisnis. Seluruh endpoint berada di bawah prefix `/api/v1`, menyertakan header `X-Request-Id` serta header keamanan HTTP, dan mengikuti format standar pada `docs/API_CONTRACT.md` tanpa memunculkan rincian exception internal atau kueri SQL pada payload response.

---

## 6. Environment Development

Pengembangan harian menggunakan layanan shared Docker lokal (`local-postgres` pada `127.0.0.1:5432` dan `local-redis` pada `127.0.0.1:6379`) melalui konfigurasi `backend/.env`. Root workspace juga menyediakan `docker-compose.yml` khusus proyek yang menyalakan `postgres` pada port host `25432` dan `redis` pada port host `26379` agar tidak bentrok dengan container lain. Layanan aplikasi berjalan native langsung dari terminal host pada port `28080` untuk backend Rust dan alokasi port `23000` untuk rencana frontend Next.js.

## 7. Struktur Folder

```text
root-project/
├── .agents/
├── .githooks/
├── .github/
├── frontend/
├── backend/
│   ├── .agents/
│   ├── .githooks/
│   ├── docs/
│   │   ├── API_CONTRACT.md
│   │   └── database/
│   │       └── ERD.md
│   ├── migrations/
│   ├── src/
│   │   ├── bin/
│   │   ├── cache/
│   │   ├── db/
│   │   ├── http/
│   │   └── modules/
│   ├── tests/
│   ├── Cargo.toml
│   ├── PRD.md
│   └── README.md
├── README.md
└── docker-compose.yml
```

## 8. Tahapan Implementasi

1. Tahap 1 (Backend Foundation & Multi-Tenancy): inisialisasi proyek Cargo (`axum`, `sqlx`, `redis`), `docker-compose.yml` root (`25432`/`26379`), binary `db_init`, skema PostgreSQL beserta `FORCE ROW LEVEL SECURITY`, extractor `TenantContext`, cache Redis tenant, dan `TenantTx`.
2. Tahap 2 (Backend Auth, Granular RBAC, & Users): modul `tenant`, modul `auth` (`Argon2id`, Access JWT 15m, Opaque Refresh Token terotasi), katalog 38 permission atomik tanpa `:manage`, evaluator RBAC berbasis cache Redis, serta manajemen Role, Permission, dan User tenant.
3. Tahap 3 (Inventaris & Frontend Dasar): modul Produk (SKU), Multi-Warehouse, Mutasi Stok atomik `FOR UPDATE` dan audit log pada backend; diikuti inisialisasi Next.js (`frontend/` pada port `23000`), subdomain middleware, dan antarmuka dasar.
4. Tahap 4 (Penjualan, Akuntansi Double-Entry, Audit, & Integrasi Akhir): modul Chart of Accounts, Invoice Penjualan beserta jurnal double-entry synchronous dan pembatalan `void`, Laporan Neraca Saldo, Audit Log, serta pengujian integrasi lintas modul.
