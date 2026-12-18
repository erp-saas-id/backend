# Aturan Git Workflow, Hook Lintas OS, & Dokumentasi

## 1. Alur Branch, Commit, PR, & Merge

- Setiap pekerjaan baru wajib dimulai dari branch kerja baru yang bercabang dari `main` dengan format `<type>/<kebab-case-bahasa-indonesia>` (`feat`, `fix`, `bugfix`, `docs`, `chore`, `perf`, `test`, `release`).
- Dilarang commit atau push langsung ke `main`/`master`. Pastikan hook repositori aktif melalui `git config core.hooksPath .githooks`.
- Staging dilakukan eksplisit per berkas (`git add -- <berkas>`), tanpa `git add .`, `git add -A`, `--all`, atau `--no-verify`.
- Format commit memakai `<type>(<scope>): <deskripsi>` dalam Bahasa Indonesia imperatif huruf kecil tanpa titik di akhir dan tanpa tanda pisah panjang.
- Perubahan pada `.agents/**` dikecualikan dari penyebutan pada pesan commit, judul PR, badan PR, maupun Release Notes apabila digabungkan dengan perubahan lain.
- Sebelum push dan merge PR, jalankan `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`, `cargo test --test '*' -- --test-threads=1`, dan `cargo build`.
- Badan Pull Request, Issue, dan lapisan atas Release Notes memakai bahasa fungsional bisnis berorientasi pengguna tanpa rujukan path internal, nama struct/fungsi, nama tabel/kolom basis data, kueri SQL, atau perintah CLI server.

## 2. Standar Penulisan Dokumentasi (Anti-AI)

- Gunakan kalimat faktual, lugas, dan spesifik tanpa pembuka artifisial, pola kontras semu, pola tiga serangkai dekoratif, atau penebalan label berulang (`**Label:**`).
- Hindari tanda pisah panjang (`—` dan `–`) di luar kode, path, atau URL; pakai tanda hubung biasa (`-`), koma, titik dua, atau pecah menjadi dua kalimat.
- Hindari kata serapan kaku (`pagu`, `paritas`, `komprehensif`, `kapabilitas`, `holistik`, `sinergi`, `krusial`, `lanskap`, `mercusuar`, `esensial`, `mulus`) serta hindari kata terlarang (`update` di luar backtick, `clean code`, `refactor`, `optimal`, `teruji`, `aman`, `phase`, `part`, `step`, `batch`).
- Dilarang meletakkan komentar di dalam blok kode contoh Markdown apa pun.
- `README.md` tidak boleh menautkan berkas internal `.agents/`, `PRD.md`, atau `checklist-progress.md`.
