# AGENTS.md

Agent wajib mematuhi konfigurasi global agen yang aktif serta seluruh aturan lokal dalam dokumen ini dan folder `.agents/rules/` secara bersamaan tanpa pengecualian. Seluruh acuan di bawah memakai jalur relatif dari root repositori `backend/` agar tetap portabel di Linux, macOS, dan Windows.

Referensi kebutuhan produk: `PRD.md`. Referensi kontrak API: `docs/API_CONTRACT.md`. Referensi skema basis data: `docs/database/ERD.md`.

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

## 2. Environment Development & Port Layanan

- Service Docker opsional pada root workspace (`../docker-compose.yml`): `postgres` pada `127.0.0.1:25432` dan `redis` pada `127.0.0.1:26379`.
- Pengembangan harian lokal dapat memakai shared Docker workstation (`127.0.0.1:5432` dan `127.0.0.1:6379`) lewat konfigurasi `.env`.
- Aplikasi backend (`127.0.0.1:28080`) dijalankan native di terminal host tanpa container aplikasi.

---

## 3. Struktur Folder & Aturan Lokal

```text
.agents/
├── AGENTS.md
├── rules/
│   ├── standar-rust-dan-basis-data.md
│   └── workflow-dan-dokumentasi.md
└── workflows/
    └── INSTRUCTION.md
```

Rincian aturan arsitektur kode dan basis data tersedia pada `.agents/rules/standar-rust-dan-basis-data.md`, sedangkan aturan Git, hook `.githooks/`, dan standar penulisan dokumen tersedia pada `.agents/rules/workflow-dan-dokumentasi.md`.

---

## 4. Batasan Eksekusi

- Implementasi mengikuti tahapan pada `.agents/workflows/INSTRUCTION.md` dan hanya dimulai dari branch baru selain `main`/`master`.
- Perubahan keputusan arsitektur (strategi multi-tenancy, model permission, format response, atau skema tabel) wajib memperbarui `PRD.md`, `docs/API_CONTRACT.md`, dan `docs/database/ERD.md` beriringan.
