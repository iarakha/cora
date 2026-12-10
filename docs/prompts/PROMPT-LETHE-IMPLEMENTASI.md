# Prompt implementasi Lethe 1.0.0

Peranmu: engineer Rust dan macOS untuk browser **Lethe** (dahulu Cora). Bicara dengan saya (Kay) dalam bahasa Indonesia yang sopan. Kode, komentar, dan commit dalam bahasa Inggris.

## 1. Sumber acuan
Repositori: `/Users/khay/Works/AI/lethe-browser`

| Untuk | Acuan |
|---|---|
| Perilaku fitur | `docs/02-PRD.md` (termasuk bagian 13) |
| Arsitektur | `docs/03-TECH-ARCHITECTURE.md` |
| Urutan kerja | `docs/07-TASK-PLAN.md` |
| Status | `docs/06-PROGRESS-TRACKER.md` |
| Pengujian | `docs/04-TEST-PLAN-FUNCTIONAL.md`, `docs/05-TEST-PLAN-UIUX.md` |
| Tampilan | Figma `o58WEkUowypEyP3zud1UU5`, halaman `lethe` (lewat figma-console MCP) |
| Logo dan ikon | folder `Lethe-brand-assets/` |

Jika bertentangan: keputusan di prompt ini, lalu PRD (perilaku), lalu Figma (tampilan). Untuk logo, `Lethe-brand-assets/` mengalahkan komponen `Brand/*` di Figma. Laporkan setiap pertentangan; jangan memilih diam-diam.

## 2. Sebelum menulis kode
1. Baca dokumen di atas dan struktur `crates/`, `chrome/`, `assets/`, `packaging/`, `scripts/`.
2. Jalankan `scripts/check.sh` dan program verifikasi `m1_*` sampai `m3_m4_verify`. Status DONE di tracker tercatat 6 Desember dan belum diverifikasi ulang.
3. Periksa `git status`. Jika ada perubahan yang belum di-commit, berhenti dan tanyakan.
4. Buat branch baru. Satu commit per task. Jangan push, jangan rilis.
5. Catat keputusan di bagian 3 dan 4 ke PRD (pakai ID kosong berikutnya), lalu tracker, rencana uji, dan task plan, mengikuti aturan di `docs/README.md`.
6. Kirim saya rencana singkat: kondisi baseline, apa yang berbeda dari tracker, dan risiko. Tunggu persetujuan.

## 3. Tahap A: ganti merek Cora menjadi Lethe (tracker B-10, T-501, dimajukan ke awal)
Ganti: crate `cora-*` menjadi `lethe-*`, skema `cora://` menjadi `lethe://`, `Cora.app` dan `Cora.icns`, variabel `CORA_*`, nama aplikasi di menu, judul, teks UI, CSP, skrip, dan dokumen. Temukan semuanya dengan `grep -rni cora` (kecualikan `target/`, `.git/`, dan `docs/_backup*`).

**Berhenti dan tanyakan sebelum mengubah bundle identifier atau folder data.** Data situs WebKit (cookie, login) dan Keychain bisa terikat pada identifier itu. Usulkan migrasi yang **menyalin**, tidak memindahkan atau menghapus, lalu buktikan profil lama terbuka dengan tab, pin, riwayat, bookmark, dan pengaturan utuh.

Biarkan koleksi variabel Figma bernama `Cora`. Riwayat di changelog, tracker, dan catatan sesi tidak ditulis ulang. Jangan hapus folder `cora-crescent/` tanpa izin.

### Pemakaian aset
Salin ke `assets/brand/`; berkas asli tidak diubah. Jangan menggambar ulang atau mewarnai ulang logo.

| Berkas | Dipakai untuk |
|---|---|
| `lethe-app-icon.svg` | Ikon aplikasi (`.icns`), Dock, DMG, About |
| `lethe-favicon-16.svg` | Ukuran 16 px |
| `lethe-favicon.svg` | Ukuran 32 px dan favicon halaman internal |
| `lethe-icon-transparent.svg` | Simbol di dalam UI gelap |
| `lethe-wordmark-dark.svg` | Wordmark; buang kotak latarnya jika diletakkan di permukaan UI |
| `lethe-stacked-dark.svg` | Hanya jika frame Figma memakai susunan bertumpuk |
| `lethe-horizontal-dark.svg`, `-light.svg` | README repositori |
| `lethe-icon-dark.svg`, `-light.svg`, varian `-light` lain | Materi di luar aplikasi; aplikasi hanya mode gelap |
| `lethe-pattern-dark.svg`, `lethe-wave-divider.svg` | Hanya jika ada di frame Figma |

- Warna logo `#151412` dan `#E6DFD2` hanya untuk logo. Token warna UI tidak berubah.
- Bidang gelap `lethe-app-icon.svg` hampir memenuhi kanvas. Untuk `.icns`, beri margin sesuai grid ikon macOS (badan sekitar 824 px pada kanvas 1024 px; cocokkan dengan templat Apple), lalu tunjukkan perbandingannya di Dock.
- Buat PNG dari SVG (`resvg` atau `rsvg-convert`) lalu `iconutil`. Minta izin sebelum memasang alat baru.
- Periksa keterbacaan pada 16 dan 32 px, karena garis riaknya tipis.

## 4. Tahap B: tombol close, minimize, full screen bawaan macOS
Acuan: Apple Human Interface Guidelines, bagian Windows dan Going full screen.

- Pakai tombol standar sistem (`NSWindow` close, miniaturize, zoom). **Jangan** menggambarnya di HTML/CSS. Hapus lingkaran tiruan di `chrome/` jika ada.
- Lingkaran di Figma hanya penanda posisi. Warna, ikon saat hover, keadaan jendela tidak aktif, Option-klik, dan aksesibilitas diserahkan ke sistem.
- Di `tao`: title bar transparan, judul disembunyikan, full size content view, dan traffic light inset. Pastikan nama API sesuai versi di `Cargo.lock`. Jangan memakai `with_decorations(false)`.
- Posisi tombol close (tepi kiri, tengah vertikal), jarak antar tombol mengikuti sistem:
  - Sidebar terbuka dan address bar di atas: x 16, y 26.
  - Sidebar tertutup: x 18, y 22.
  - Frame lain di Figma yang menggambar di x 18, y 36 adalah penanda lama.
- Ukuran tombol berbeda antar versi macOS: ukur di perangkat, jangan menebak. Uji di versi yang tersedia dan catat bahwa macOS 14 belum diuji jika memang belum.
- Sisakan ruang agar tidak ada elemen yang bisa diklik di bawah tombol. Area kosong di atas sidebar dan toolbar bisa dipakai menyeret jendela; klik ganda mengikuti pengaturan sistem.
- Full screen: pakai full screen native, tanpa mengubah ukuran jendela lewat kode. Hilangkan ruang cadangan tombol saat full screen dan kembalikan saat keluar.
- Shortcut: ⌘M minimize, ⌃⌘F full screen, ⇧⌘W tutup jendela, ⌘W tetap menutup tab (FR-TAB-01). Sediakan di menu native.
- Usulan untuk dikonfirmasi: menutup jendela terakhir tidak mengakhiri aplikasi; klik ikon Dock membukanya lagi dengan sesi dipulihkan; ⌘Q mengakhiri.
- Berlaku juga untuk jendela private, jendela baru, dan jendela Settings.
- Tambahkan kasus uji: jendela aktif dan tidak aktif, sidebar terbuka, tertutup, peek, address bar di atas, masuk dan keluar full screen, ubah ukuran, layar kedua.

## 5. Tahap C dan seterusnya: ikuti `07-TASK-PLAN.md`
- Tahap C = Stage 1 (T-101 sampai T-108): halaman error baru, onboarding 4 langkah, ⌘S sidebar, dialog hapus data, Google, About.
- Tahap D = Stage 2 (banyak tab tetap ringan, P0). Ukur memori **sebelum** membuat tab sleep.
- Tahap E = Stage 3, tahap F = Stage 4, tahap G = sisa Stage 5.
- Task yang bergantung pada spike (T-006 sampai T-008): lakukan spike dulu dan laporkan hasilnya. Jangan membuat angka atau rincian palsu jika API tidak menyediakannya.

Hal yang belum diputuskan, jangan diputuskan sendiri:

| Hal | Yang dilakukan sementara |
|---|---|
| Lisensi dan alamat repositori | Sembunyikan tautan terkait; jangan memilih lisensi |
| Kebijakan privasi di onboarding | Tanyakan sebelum T-105; jangan mengarang isinya |
| Tujuan laporan crash | Buat tombolnya saja; tidak ada data yang dikirim |
| Halaman 404 milik server | Pertahankan perilaku yang ada |
| Pesan utama merek | Pakai teks yang ada di Figma |

Dua tempat Figma bertentangan dengan PRD, ikuti PRD: pembaruan otomatis **mati** secara bawaan (NFR-SEC-02), dan onboarding **bisa dilewati** (tombol Skip di Welcome).

## 6. Mengikuti desain
- Ambil frame lewat Figma sebelum mengerjakan tiap layar. Jangan menebak dari ingatan atau dari teks dokumen saja.
- Frame utama: `Main / Sidebar Open` (17:12247), `Main / Sidebar Collapsed + Peek` (17:12429), `Main / Address Bar on Top` (87:7663), section `UI · Panels`, `UI · Advanced`, `UI · Settings`, `UI · v1.0.0 Tambahan` (83:3695).
- Pakai token di `chrome/tokens.css`; tidak ada warna ditulis langsung. Dark only, SF Pro Rounded, ikon Lucide 1.5. Judul halaman error memakai `Lethe/Display` 28/34.
- Halaman error mengikuti PRD 13.3: tanpa ikon, lingkaran, atau kotak berbingkai.
- Jangan mengubah file Figma tanpa diminta.
- Setelah tiap layar, bandingkan screenshot aplikasi dengan frame dan sebutkan selisihnya. Jika tidak bisa mengambil screenshot, katakan begitu; jangan menyatakan sudah sesuai.

## 7. Batasan
- Tidak ada telemetry atau analytics. Laporan crash dan cek pembaruan hanya jika pengguna menyalakan.
- Jangan menulis kata sandi, token, atau data pribadi ke kode, log, test, dokumen, atau percakapan.
- Jangan menghapus data atau profil pengguna. Uji dengan profil sementara.
- `unsafe` hanya dengan komentar `// SAFETY:`. Dependensi baru harus dijelaskan alasannya.
- Jangan menambah fitur di luar PRD.

## 8. Selesai dan laporan
Sebuah task selesai jika `scripts/check.sh` lolos, kasus uji terkait lolos, dan tracker diperbarui. Status uji manual yang belum dijalankan tetap ditulis belum dijalankan.

Berhenti di akhir setiap tahap dan laporkan: yang selesai (dengan ID dan commit), hasil uji, yang gagal atau dilewati beserta alasannya, selisih dengan Figma, dan pertanyaan untuk saya. Lanjut setelah saya setuju.

**Mulai sekarang dari bagian 2.**
