# Product Requirement Document (PRD)

## Projek: Decoupled Multi-Tenant ERP System

---

## 1. Ringkasan Projek

Sistem ERP berbasis Software-as-a-Service (SaaS) multi-tenant. Satu instance backend dan frontend melayani banyak tenant (perusahaan) dengan isolasi data pada level baris (row-level), dijaga oleh PostgreSQL Row-Level Security (RLS). Sistem mencakup tiga domain inti: Manajemen Pengguna & Tenant, Inventaris & Gudang, serta Penjualan dan Akuntansi Double-Entry dengan pencatatan jurnal otomatis dan jejak audit.

---

## 2. Spesifikasi Teknologi

| Layer | Teknologi |
| :--- | :--- |
| Backend API | Rust (`axum`, `tower`, `tower-http`) |
| Database | PostgreSQL 16 dengan Row-Level Security |
| Lapisan Akses DB & Migrasi | `sqlx` (PostgreSQL driver + migrasi SQL) |
| Cache & Token Store | Redis 8 (`redis` async `ConnectionManager`) |
| Password Hashing & Token | `argon2` (Argon2id), JWT HS256 (`jsonwebtoken`), Opaque Refresh Token (SHA-256) |
| Frontend | Next.js (App Router, TypeScript) |
| UI | Tailwind CSS, Shadcn/ui |
| State Management | Zustand |
| Komunikasi | REST API (`/api/v1`), JWT via HTTP-Only Cookie + fallback Bearer |

---

## 3. Arsitektur Multi-Tenancy

**Strategi: Shared Database, Shared Table dengan kolom `tenant_id` + PostgreSQL Row-Level Security (RLS).**

Ketentuan:

- Setiap tabel yang menyimpan data milik tenant wajib memiliki kolom `tenant_id` (foreign key berindeks B-Tree ke tabel `tenants`).
- Setiap tabel milik tenant mengaktifkan `ENABLE ROW LEVEL SECURITY` dan `FORCE ROW LEVEL SECURITY` dengan policy `USING` dan `WITH CHECK` berbasis `NULLIF(current_setting('app.current_tenant_id', true), '')::uuid`.
- Koneksi aplikasi runtime menggunakan role non-superuser (`erp_app_user`, `NOBYPASSRLS`). Role tersebut disiapkan lewat binary lintas OS `db_init` berparameter environment tanpa menyimpan password di berkas migrasi SQL.
- Resolusi tenant dilakukan melalui extractor `TenantContext` yang membaca subdomain dari header `Host` (mengabaikan suffix port) dan fallback kondisional header `X-Tenant-Slug` saat akses melalui apex/localhost ketika `TRUST_TENANT_HEADER=true`.
- Nilai `tenant_id` dioper secara eksplisit ke lapisan service dan repository (bukan context implisit thread-local). Setiap operasi DB tenant dibuka lewat `TenantTx::begin(&pool, tenant_id)` yang langsung mengeksekusi `SELECT set_config('app.current_tenant_id', $1, true)` secara parameterized pada transaksi yang sama.
- Tidak ada migrasi skema per tenant. Tenant baru hanya menambah baris di tabel `tenants` beserta data seed role sistem dan Chart of Accounts bawaan dalam satu transaksi atomik.

---

## 4. Kebutuhan Fungsional

### Modul 1: Manajemen Tenant, Autentikasi, & RBAC Atomik Granular

- **Registrasi Tenant Baru**: membuat baris baru pada `tenants`, tiga role sistem bawaan (`Owner`, `Manager`, `Staff`) beserta pemetaan permission-nya, user pertama dengan role `Owner`, serta 4 akun default Chart of Accounts (`1001` Kas, `1002` Piutang Usaha, `1003` Persediaan, `4001` Pendapatan) dalam satu transaksi atomik.
- **Model Atomik Granular Permission**: katalog permission global memakai format `module:resource:action` tanpa aksi payung `:manage`. Seluruh aksi ditulis eksplisit (`view`, `create`, `update`, `delete`, dan aksi domain diskrit seperti `in`, `out`, `transfer`, `adjust`, `void`, `assign`, `revoke`).
- **Evaluasi RBAC & Manajemen Role/User**:
  - Endpoint dijaga evaluator granular dengan default logika `AND` (seluruh izin yang disyaratkan wajib terpenuhi).
  - Evaluasi izin membaca himpunan permission efektif dari Redis cache (`rbac:user_perms:{tenant_id}:{user_id}`) dengan fallback query `TenantTx` ke PostgreSQL, bukan membaca klaim JWT statis, sehingga pencabutan izin langsung berlaku setelah invalidasi cache.
  - Menyediakan endpoint CRUD role tenant, assignment/revocation permission ke role secara atomik, serta CRUD user tenant dan assignment/revocation role user dengan proteksi terhadap penghapusan/pelepasan role `Owner` terakhir serta role sistem `Owner`.
- **Autentikasi**:
  - Password di-hash menggunakan `Argon2id` pada thread pool blocking terpisah (`spawn_blocking`).
  - Login menerbitkan Access JWT pendek (15 menit, memuat klaim `sub`, `tenant_id`, `typ: "access"`, `jti`, `exp`) dan Opaque Refresh Token 256-bit yang di-hash SHA-256 sebelum disimpan di Redis.
  - Kedua token dikirim sebagai HTTP-Only cookie (`access_token` dan `refresh_token`), dengan fallback header `Authorization: Bearer` untuk Access JWT pada klien non-browser atau integrasi API.
  - Setiap Access JWT divalidasi kesesuaian `claims.tenant_id == resolved_tenant.id` untuk menutup akses lintas tenant.
  - Pembaruan token melalui `/api/v1/auth/refresh-token` menerapkan rotasi refresh token dan deteksi pemakaian ulang (reuse token lama langsung mencabut seluruh family sesi terkait di Redis).
  - Logout mencabut family refresh token dari Redis dan membersihkan cookie.

### Modul 2: Manajemen Inventaris & Gudang

- **Manajemen Produk (SKU)**: CRUD produk dengan kode SKU unik per tenant, harga beli dan harga jual dalam integer satuan mata uang terkecil (`BIGINT`), serta batas stok minimum (`min_stock`). Penghapusan ditolak bila produk masih menyimpan stok positif atau sudah tercatat pada mutasi stok atau item invoice.
- **Multi-Warehouse Support**: CRUD lokasi gudang dan pelacakan stok per pasangan `(gudang, produk)` pada `warehouse_stocks`, termasuk indikator `isLowStock` ketika `quantity <= min_stock`.
- **Mutasi Stok Atomik**: mendukung mutasi `in`, `out`, `transfer`, dan `adjust` dengan izin atomik per jenis mutasi pada tabel `stock_movements`. Setiap mutasi mengeksekusi penguncian baris `SELECT ... FOR UPDATE` dalam urutan deterministik `(warehouse_id ASC, product_id ASC)` guna mencegah race condition maupun deadlock saat transaksi transfer konkuren, serta mencatat entri `audit_logs` dalam transaksi yang sama. Mutasi manual dapat di-soft-delete dengan pembalikan stok atomik selama tidak memicu stok negatif.

### Modul 3: Penjualan & Otomatisasi Buku Besar (Double-Entry Ledger)

- **Chart of Accounts (COA)**: 4 akun sistem bawaan (`1001` Kas, `1002` Piutang Usaha, `1003` Persediaan, `4001` Pendapatan) tersedia sejak registrasi tenant dan dilindungi dari perubahan kode atau penghapusan. Owner/Manager dapat menambah, mengubah, atau menghapus akun non-sistem yang belum dipakai pada jurnal.
- **Pembuatan Invoice Penjualan**: mencatat header invoice beserta daftar item dari gudang tertentu dengan metode pembayaran `cash` atau `credit`.
- **Otomatisasi Akuntansi (Synchronous)**: dalam satu `TenantTx` yang sama, pembuatan invoice memotong stok gudang (`FOR UPDATE`), menulis catatan `stock_movements` (`out`), membuat `invoices` dan `invoice_items`, mencatat `journal_entries` beserta baris `journal_lines` seimbang (Debit `1001` Kas atau `1002` Piutang Usaha, Kredit `4001` Pendapatan), serta menyimpan `audit_logs`. Seluruh perubahan tercatat bersama atau rollback total bila terjadi kekurangan stok.
- **Pembatalan Invoice (`void`) & Laporan**: pembatalan invoice dijalankan secara atomik untuk mengembalikan stok gudang, menerbitkan jurnal pembalik seimbang, dan mencatat `audit_logs`. Invoice berstatus `voided` dapat di-soft-delete (`deleted_at`). Tersedia laporan Neraca Saldo (`trial-balance`) yang mengagregasi debit dan kredit per akun dan memverifikasi keseimbangan total.

---

## 5. Kebutuhan Non-Fungsional

- **Resolusi Tenant**: sumber utama berasal dari subdomain header `Host` (strip port, pola `{slug}.domain.com` atau `{slug}.localhost`). Saat host berupa apex atau `localhost` dan `TRUST_TENANT_HEADER=true`, sistem menerima header `X-Tenant-Slug` dari BFF/frontend atau klien uji. Bila subdomain `Host` dan `X-Tenant-Slug` hadir dengan nilai berbeda, request ditolak dengan `400 Bad Request`.
- **Keamanan Lintas Domain**: CORS pada backend dikonfigurasi menerima origin dengan pola wildcard subdomain terdaftar (`*.domain.com` dan `*.localhost`) beserta `allow_credentials(true)`.
- **Performa & Caching**: Redis menyimpan cache profil tenant (`tenant:slug:{slug}`), cache himpunan permission efektif user (`rbac:user_perms:{tenant_id}:{user_id}`), serta metadata opaque refresh token ter-hash (`auth:refresh:{sha256}`). Invalidasi dilakukan langsung setiap kali profil tenant, role, role-permission, user, atau user-role berubah.
- **Audit Trail & Soft-Delete**: entity transaksional (`stock_movements`, `invoices`, `journal_entries`) menggunakan kolom `deleted_at`. Tabel `audit_logs` mencatat `actor_id`, `entity_type`, `entity_id`, `action`, `metadata` (`JSONB`), `request_id`, dan timestamp dalam transaksi yang sama dengan mutasi bisnis.
- **Standar Format Response**: seluruh endpoint mengikuti `docs/API_CONTRACT.md` pada prefix `/api/v1` dengan header `X-Request-Id` dan header keamanan HTTP.

Response sukses:

```json
{
  "success": true,
  "data": {},
  "message": "string (optional)"
}
```

Response error:

```json
{
  "success": false,
  "message": "string",
  "errors": null,
  "timestamp": "2026-07-10T10:00:00.000Z",
  "path": "/api/v1/products"
}
```

Ketentuan:

- HTTP status code menjadi source of truth pada response header, tidak diduplikasi dalam body JSON.
- `errors` bertipe array `[{ "field": "...", "message": "..." }]` untuk galat validasi `422`, atau `null` untuk galat umum (`400`, `401`, `403`, `404`, `409`, `500`).
- Nama tipe galat internal atau detail query SQL tidak dimasukkan ke body response, hanya dicatat di server-side structured log bersama `request_id`.

---

## 6. Environment Development

- **Layanan Pendukung (PostgreSQL 16 & Redis 8)**:
  - Pengembangan harian memakai shared Docker workstation (`local-postgres` pada `127.0.0.1:5432` dan `local-redis` pada `127.0.0.1:6379`) melalui konfigurasi `backend/.env`.
  - Workspace root juga menyediakan `docker-compose.yml` khusus proyek yang hanya menjalankan service `postgres` pada port host `25432` dan `redis` pada port host `26379` agar tidak bentrok dengan layanan host lain.
- **Aplikasi (backend & frontend)**:
  - Backend Rust dan frontend Next.js dijalankan native langsung pada terminal host, bukan di dalam container aplikasi.
  - Alokasi port aplikasi dibuat jauh dari rentang umum: backend Rust berjalan di `127.0.0.1:28080`, sedangkan frontend Next.js dialokasikan pada port `23000`.

## 7. Struktur Folder

```text
root-project/
├── frontend/
├── backend/
│   ├── migrations/
│   ├── docs/
│   │   └── API_CONTRACT.md
│   ├── src/
│   │   ├── bin/
│   │   ├── cache/
│   │   ├── db/
│   │   ├── http/
│   │   └── modules/
│   ├── tests/
│   ├── .agents/
│   │   ├── AGENTS.md
│   │   └── workflows/
│   │       └── INSTRUCTION.md
│   ├── Cargo.toml
│   ├── PRD.md
│   └── README.md
├── .github/
├── README.md
└── docker-compose.yml
```

Ketentuan:

- `docker-compose.yml` berada di root dan hanya mendefinisikan service `postgres` (`25432`) serta `redis` (`26379`).
- `frontend/` dan `backend/` adalah proyek independen dengan manifest (`package.json` vs `Cargo.toml`) dan `.env` masing-masing.
- `backend/docs/` menyimpan kontrak teknis (`API_CONTRACT.md`).
- `backend/.agents/AGENTS.md` dan `backend/.agents/workflows/INSTRUCTION.md` menyimpan konvensi pengembangan backend.

## 8. Tahapan Implementasi

1. **Tahap 1 (Backend Foundation & Multi-Tenancy)**: inisialisasi proyek Cargo (`axum`, `sqlx`, `redis`), `docker-compose.yml` root (`25432`/`26379`), binary `db_init`, skema PostgreSQL + `ENABLE/FORCE ROW LEVEL SECURITY` (`USING` + `WITH CHECK`), extractor `TenantContext` + Redis tenant cache, dan `TenantTx` dengan `set_config` parameterized.
3. **Tahap 2 (Backend Auth, Granular RBAC, & Users)**: modul `tenant`, modul `auth` (`Argon2id`, Access JWT 15m + validasi tenant, Opaque Refresh Token terotasi di Redis, registrasi atomik + 3 role sistem + 4 COA), katalog 38 atomik granular permission tanpa `:manage`, evaluator RBAC berbasis Redis cache, serta endpoint manajemen Role, Permission, dan User tenant.
3. **Tahap 3 (Backend Inventaris & Frontend Dasar)**: modul Produk (SKU), modul Multi-Warehouse, modul Mutasi Stok atomik dengan row lock deterministik `FOR UPDATE` dan audit log pada backend; diikuti inisialisasi Next.js (`frontend/`), subdomain middleware, dan UI dasar pada port `23000`.
4. **Tahap 4 (Backend Penjualan, Akuntansi, Audit, & Integrasi Akhir)**: modul Chart of Accounts, Invoice Penjualan + Jurnal Double-Entry synchronous + pembatalan (`void`), Laporan Neraca Saldo, Audit Log, serta verifikasi integrasi penuh lintas modul.
