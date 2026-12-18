# AGENTS.md

> [!IMPORTANT]
> Agent wajib mematuhi aturan global pada `~/.gemini/config/AGENTS.md` (atau `%USERPROFILE%\.gemini\config\AGENTS.md` di Windows) serta aturan lokal dalam dokumen ini secara bersamaan tanpa kecuali.

Konvensi global untuk pengembangan **Decoupled Multi-Tenant ERP System**. Referensi kebutuhan produk: `PRD.md`. Referensi kontrak API: `docs/API_CONTRACT.md`.

---

## 1. Tech Stack

| Layer | Teknologi |
| :--- | :--- |
| Backend | Rust (`axum`, `tower`, `tower-http`), `sqlx` (PostgreSQL 16), Redis 8 (`ConnectionManager`) |
| Frontend | Next.js (App Router, TypeScript), Tailwind CSS, Shadcn/ui, Zustand |
| Auth | `Argon2id`, Access JWT via HTTP-Only Cookie (+ Bearer fallback), Opaque Refresh Token ter-hash di Redis dengan rotasi |
| RBAC | Atomik granular permission (`module:resource:action`, tanpa `:manage`), dievaluasi dari Redis cache (fallback `TenantTx` DB) |
| Multi-Tenancy | Shared Table + `tenant_id` + PostgreSQL `FORCE RLS` (`USING` & `WITH CHECK`), extractor `TenantContext` + `TenantTx` |

---

## 2. Environment Development

- Service Docker opsional pada root `docker-compose.yml`: `postgres` (`127.0.0.1:25432`) dan `redis` (`127.0.0.1:26379`).
- Pengembangan harian lokal dapat memakai shared Docker workstation (`127.0.0.1:5432` dan `127.0.0.1:6379`) lewat konfigurasi `backend/.env`.
- Aplikasi backend (`127.0.0.1:28080`) dan frontend (`127.0.0.1:23000`) dijalankan native di terminal host, bukan di dalam container aplikasi.

---

## 3. Struktur Folder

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
│   └── profile/
│       └── README.md
├── README.md
└── docker-compose.yml
```

- `backend/docs/` berisi dokumen referensi teknis (`API_CONTRACT.md`).
- `frontend/` dan `backend/` adalah proyek independen dengan manifest dan `.env` sendiri.

---

## 4. Konvensi Backend (Rust + Axum + SQLx)

- Pattern layer: Handler (`routes.rs`) -> Service (`service.rs`) -> Repository (`repo.rs`). Kueri basis data tidak boleh ditempatkan di handler, dan logika bisnis serta aturan transaksi tidak boleh ditempatkan di handler.
- Konteks tenant dioper eksplisit lewat extractor `TenantContext` dan dibungkus ke `TenantTx::begin(&pool, tenant_id)` yang langsung mengeksekusi parameterized `SELECT set_config('app.current_tenant_id', $1, true)` pada transaksi yang sama.
- Dilarang memakai `SELECT *` pada kueri aplikasi; sebutkan seluruh kolom secara eksplisit dan gunakan query terketik `sqlx::query_as`.
- Otorisasi endpoint wajib menggunakan guard granular permission (`require_all_permissions` / `require_any_permissions`) berbasis Redis cache tanpa `:manage` dan memeriksa kecocokan `claims.tenant_id == tenant.id`.
- Mutasi stok wajib dijalankan dalam `TenantTx` dengan penguncian baris `SELECT ... FOR UPDATE` dalam urutan deterministik `(warehouse_id ASC, product_id ASC)` dan mencatat `audit_logs` pada transaksi yang sama.
- Invoice dan jurnal akuntansi double-entry dibuat secara synchronous dalam satu `TenantTx`, tanpa Event Emitter asinkron.
- Format response wajib mematuhi `docs/API_CONTRACT.md` (`/api/v1`, JSON `camelCase`, angka moneter integer `BIGINT`).
- Seluruh berkas baru mematuhi batas baris SRP (`routes.rs` <= 350, `service.rs` <= 450, `repo.rs` <= 500, fungsi <= 50 baris) tanpa trait 1:1 spekulatif.

---

## 5. Konvensi Frontend (Next.js)

- Resolusi tenant: subdomain middleware, tidak menggunakan dynamic route `[tenantId]`.
- State management global: Zustand. State lokal komponen tetap memakai `useState`/`useReducer`.
- Komponen UI: Shadcn/ui sebagai basis, kustomisasi lewat Tailwind, tidak membuat komponen UI dasar dari nol jika varian Shadcn/ui tersedia.

---

## 6. Git Workflow

- Commit lokal dilakukan per cakupan logis tanpa perlu persetujuan terpisah setelah rencana disetujui.
- Push ke remote wajib persetujuan eksplisit dari pengguna.
- Sebelum eksekusi task yang membuat branch, konfirmasi nama branch ke pengguna terlebih dahulu.
- Format commit: Conventional Commits Bahasa Indonesia imperatif (`feat:`, `fix:`, `chore:`, `docs:`, `test:`).
- Jalankan `cargo fmt --check` dan `cargo clippy --all-targets --all-features -- -D warnings` sebelum commit.

---

## 7. Efisiensi Konteks

- Baca hanya berkas yang relevan dengan tugas berjalan, bukan seluruh isi `docs/` secara sekaligus.
- Rujuk dokumen teknis (`API_CONTRACT.md`, `PRD.md`) sesuai kebutuhan bagian yang dikerjakan.

---

## 8. Batasan Eksekusi

- Implementasi mengikuti tahapan pada `INSTRUCTION.md`, tidak melompati tahapan tanpa instruksi atau persetujuan pengguna.
- Perubahan keputusan arsitektur (strategi multi-tenancy, stack backend, model permission, format response) wajib memperbarui `PRD.md` dan `API_CONTRACT.md` beriringan sebelum atau bersamaan dengan implementasi.

## Referensi Dokumen

- Requirement lengkap: @PRD.md
- Kontrak API & format response: @docs/API_CONTRACT.md
- Tahapan implementasi: @.agents/workflows/INSTRUCTION.md
