# API Contract & Response Standardization

Referensi kebutuhan fungsional: `PRD.md` Bagian 4 dan 5. Skema basis data: `docs/database/ERD.md`.

---

## 1. Base URL, Port, & Versioning

```text
https://{tenant-slug}.domain.com/api/v1
```

Pada lingkungan lokal pengembangan terminal host:

```text
http://{tenant-slug}.localhost:28080/api/v1
```

Setiap perubahan yang memutus kompatibilitas struktur request atau response menaikkan versi prefix menjadi `/api/v2`. Rute di bawah `/api/v1` atau di luar prefix yang tidak terdaftar mengembalikan HTTP `404` dalam amplop JSON standar.

---

## 2. Format Response

### 2.1 Response Sukses

```json
{
  "success": true,
  "data": {},
  "message": "Product created"
}
```

Field `data` berbentuk object untuk resource tunggal atau array untuk daftar resource, sedangkan `message` bersifat opsional dan hanya disertakan pada aksi mutasi yang memerlukan teks konfirmasi.

### 2.2 Response Sukses: List / Paginated

```json
{
  "success": true,
  "data": [],
  "meta": {
    "page": 1,
    "limit": 20,
    "total": 145,
    "totalPages": 8
  }
}
```

Query parameter paginasi memakai `?page=1&limit=20` dengan nilai bawaan `page=1`, `limit=20`, dan batas maksimal `limit=100`. Parameter di luar rentang menghasilkan respons validasi `422`.

### 2.3 Response Error

```json
{
  "success": false,
  "message": "Resource not found",
  "errors": null,
  "timestamp": "2026-07-10T10:00:00.000Z",
  "path": "/api/v1/products"
}
```

Contoh respons galat validasi (`errors` berisi array per field):

```json
{
  "success": false,
  "message": "Validation failed",
  "errors": [
    { "field": "adminEmail", "message": "adminEmail must be a valid email" },
    { "field": "adminPassword", "message": "adminPassword must be at least 8 characters" }
  ],
  "timestamp": "2026-07-10T10:00:00.000Z",
  "path": "/api/v1/auth/register"
}
```

Field `errors` bernilai `null` pada galat non-validasi (`400`, `401`, `403`, `404`, `409`, `500`), dan berbentuk array objek `{ "field", "message" }` (termasuk path bertingkat seperti `items[0].quantity`) pada galat `422`. Nama tipe galat internal serta rincian SQL tidak pernah dimuat di body JSON dan hanya dicatat pada structured log server bersama `X-Request-Id`.

---

## 3. Konvensi HTTP Status Code

| Kode | Kondisi |
| :--- | :--- |
| `200` | Permintaan berhasil (`GET`, `PATCH`, `PUT`, `DELETE`, serta `POST` login, logout, refresh-token, dan void) |
| `201` | Resource baru berhasil dibuat (`POST` registrasi dan pembuatan resource) |
| `400` | Request tidak valid (JSON cacat, UUID path tidak valid, atau konflik subdomain vs `X-Tenant-Slug`) |
| `401` | Token tidak ada, tidak valid, kedaluwarsa, refresh token dipakai ulang, atau token tidak cocok dengan tenant |
| `403` | Token valid tetapi izin tidak mencukupi atau status tenant nonaktif |
| `404` | Resource, route, atau tenant tidak ditemukan |
| `409` | Konflik state bisnis (duplikat slug/email/SKU/kode, stok kurang, proteksi Owner terakhir, atau proteksi akun sistem) |
| `422` | Validasi skema input gagal (per-field) |
| `500` | Galat internal server |

---

## 4. Konvensi Naming, Header, & Resolusi Tenant

Resource memakai bentuk jamak, huruf kecil, dan `kebab-case` untuk multi-kata (`/stock-movements`, `/journal-entries`, `/audit-logs`). Relasi bersarang berada di bawah entitas induk (`/warehouses/{warehouseId}/stocks`, `/roles/{id}/permissions`, `/users/{id}/roles`), sedangkan aksi non-CRUD memakai sub-path kata kerja (`/invoices/{id}/void`, `/auth/refresh-token`).

| Header | Keterangan |
| :--- | :--- |
| `Host` | Sumber utama resolusi tenant dari subdomain `{slug}.{BASE_DOMAIN}` atau `{slug}.localhost` (port dihapus otomatis) |
| `X-Tenant-Slug` | Fallback kondisional saat `Host` adalah apex/`localhost` dan `TRUST_TENANT_HEADER=true`; konflik dengan subdomain `Host` ditolak dengan `400` |
| `Authorization` | Fallback `Bearer <access_token>` ketika cookie `access_token` tidak dikirim oleh klien |
| `X-Request-Id` | UUID korelasi per permintaan (diteruskan bila dikirim klien dalam format UUID valid, atau dibangkitkan UUID v7 baru) |

Pengaturan cookie autentikasi:

- `access_token`: `HttpOnly`, `SameSite=Lax`, `Path=/`, `Max-Age=900`, `Secure` mengikuti `COOKIE_SECURE`.
- `refresh_token`: `HttpOnly`, `SameSite=Lax`, `Path=/api/v1/auth`, `Max-Age=604800`, `Secure` mengikuti `COOKIE_SECURE`.

---

## 5. Konvensi Request & Response Body

Penamaan seluruh field JSON memakai `camelCase`, stempel waktu memakai format ISO 8601 UTC (`2026-07-10T10:00:00.000Z`), dan seluruh angka moneter memakai integer utuh pada satuan terkecil (`BIGINT`) tanpa tipe floating-point.

---

## 6. Katalog Endpoint Backend (`/api/v1`)

### 6.1 Health & Profil Tenant

| Metode & Jalur | Permission / Akses | Status Sukses |
| :--- | :--- | :--- |
| `GET /api/v1/health` | Publik | `200` |
| `GET /api/v1/tenant` | `tenant:profile:view` | `200` |
| `PATCH /api/v1/tenant` | `tenant:profile:update` | `200` |

### 6.2 Autentikasi

| Metode & Jalur | Permission / Akses | Status Sukses |
| :--- | :--- | :--- |
| `POST /api/v1/auth/register` | Publik (apex/non-tenant) | `201` |
| `POST /api/v1/auth/login` | Tenant-scoped | `200` |
| `POST /api/v1/auth/refresh-token` | Tenant-scoped (cookie `refresh_token`) | `200` |
| `POST /api/v1/auth/logout` | Tenant-scoped | `200` |
| `GET /api/v1/auth/me` | Terautentikasi | `200` |

### 6.3 RBAC & Manajemen User Tenant

Seluruh izin memakai format atomik `module:resource:action` tanpa `:manage` dan dievaluasi dengan logika default `AND`.

| Metode & Jalur | Permission Wajib | Status Sukses |
| :--- | :--- | :--- |
| `GET /api/v1/permissions` | `rbac:permission:view` | `200` |
| `GET /api/v1/roles` | `rbac:role:view` | `200` |
| `POST /api/v1/roles` | `rbac:role:create` | `201` |
| `GET /api/v1/roles/{id}` | `rbac:role:view` | `200` |
| `PATCH /api/v1/roles/{id}` | `rbac:role:update` | `200` |
| `DELETE /api/v1/roles/{id}` | `rbac:role:delete` | `200` |
| `PUT /api/v1/roles/{id}/permissions` | `rbac:role_permission:assign` & `rbac:role_permission:revoke` | `200` |
| `POST /api/v1/roles/{id}/permissions` | `rbac:role_permission:assign` | `200` |
| `DELETE /api/v1/roles/{id}/permissions/{permissionId}` | `rbac:role_permission:revoke` | `200` |
| `GET /api/v1/users` | `rbac:user:view` | `200` |
| `POST /api/v1/users` | `rbac:user:create` | `201` |
| `GET /api/v1/users/{id}` | `rbac:user:view` | `200` |
| `PATCH /api/v1/users/{id}` | `rbac:user:update` | `200` |
| `DELETE /api/v1/users/{id}` | `rbac:user:delete` | `200` |
| `PUT /api/v1/users/{id}/roles` | `rbac:user_role:assign` & `rbac:user_role:revoke` | `200` |
| `POST /api/v1/users/{id}/roles` | `rbac:user_role:assign` | `200` |
| `DELETE /api/v1/users/{id}/roles/{roleId}` | `rbac:user_role:revoke` | `200` |

### 6.4 Inventaris & Gudang

| Metode & Jalur | Permission Wajib | Status Sukses |
| :--- | :--- | :--- |
| `GET /api/v1/products` | `inventory:product:view` | `200` |
| `POST /api/v1/products` | `inventory:product:create` | `201` |
| `GET /api/v1/products/{id}` | `inventory:product:view` | `200` |
| `PATCH /api/v1/products/{id}` | `inventory:product:update` | `200` |
| `DELETE /api/v1/products/{id}` | `inventory:product:delete` | `200` |
| `GET /api/v1/warehouses` | `inventory:warehouse:view` | `200` |
| `POST /api/v1/warehouses` | `inventory:warehouse:create` | `201` |
| `GET /api/v1/warehouses/{id}` | `inventory:warehouse:view` | `200` |
| `PATCH /api/v1/warehouses/{id}` | `inventory:warehouse:update` | `200` |
| `DELETE /api/v1/warehouses/{id}` | `inventory:warehouse:delete` | `200` |
| `GET /api/v1/warehouses/{warehouseId}/stocks` | `inventory:stock:view` | `200` |
| `GET /api/v1/stock-movements` | `inventory:stock:view` | `200` |
| `POST /api/v1/stock-movements` | `inventory:stock:{in\|out\|transfer\|adjust}` sesuai `movementType` | `201` |
| `DELETE /api/v1/stock-movements/{id}` | `inventory:stock:adjust` | `200` |

### 6.5 Penjualan, Akuntansi, & Audit Log

| Metode & Jalur | Permission Wajib | Status Sukses |
| :--- | :--- | :--- |
| `GET /api/v1/accounts` | `accounting:account:view` | `200` |
| `POST /api/v1/accounts` | `accounting:account:create` | `201` |
| `GET /api/v1/accounts/{id}` | `accounting:account:view` | `200` |
| `PATCH /api/v1/accounts/{id}` | `accounting:account:update` | `200` |
| `DELETE /api/v1/accounts/{id}` | `accounting:account:delete` | `200` |
| `GET /api/v1/invoices` | `accounting:invoice:view` | `200` |
| `POST /api/v1/invoices` | `accounting:invoice:create` | `201` |
| `GET /api/v1/invoices/{id}` | `accounting:invoice:view` | `200` |
| `POST /api/v1/invoices/{id}/void` | `accounting:invoice:void` | `200` |
| `DELETE /api/v1/invoices/{id}` | `accounting:invoice:void` | `200` |
| `GET /api/v1/journal-entries` | `accounting:journal:view` | `200` |
| `GET /api/v1/journal-entries/{id}` | `accounting:journal:view` | `200` |
| `GET /api/v1/reports/trial-balance` | `accounting:report:view` | `200` |
| `GET /api/v1/audit-logs` | `audit:log:view` | `200` |
