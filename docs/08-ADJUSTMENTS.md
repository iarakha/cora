# Lethe Browser: daftar adjust dan enhancement

Tanggal: 2026-12-11. Versi: 1.0.0. Daftar kerja untuk hal yang **belum selesai**: perlu dibetulkan (adjust), ditingkatkan (enhance) atau dicek. Item yang sudah selesai dihapus dari sini; catatannya ada di `06-PROGRESS-TRACKER.md` dan riwayat git.

**Cara pakai:** tulis temuan Anda di bagian 1, satu baris per hal, dengan bahasa bebas (nomor berikutnya U-28). Screenshot boleh dikirim lewat chat. Prioritas adalah usulan, silakan diubah.

- **Jenis:** `Adjust` (sudah ada, perlu dibetulkan), `Enhance` (ditambah atau ditingkatkan), `Cek` (belum pasti ada masalah)
- **Prioritas:** `Tinggi`, `Sedang`, `Rendah`
- **Status:** `Baru`, `Dikerjakan`, `Ditunda`

## 1. Temuan Anda

| ID | Halaman atau fitur | Yang terjadi sekarang | Yang diinginkan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|---|
| U-08 | Alamat link saat kursor di atas link | Muncul di bagian atas. Penyebab belum diperiksa | Tampil di kanan bawah | Adjust | Tinggi | Baru |
| U-09 | Notifikasi (toast) | Masih banyak bug; contoh kasus belum dicatat | Notifikasi tampil benar di semua keadaan | Adjust | Tinggi | Baru |
| U-10 | Halaman Settings | Tidak bisa di-scroll | Semua isi Settings bisa dijangkau | Adjust | Tinggi | Baru |
| U-11 | Shortcut keyboard | Daftarnya belum lengkap; mengubah shortcut belum bisa | Shortcut lebih lengkap | Enhance | Rendah | Baru |
| U-12 | Ikon tab yang sedang tidur | Favicon tidak tampil | Favicon tetap tampil saat tab tidur | Adjust | Tinggi | Baru |
| U-13 | Isi halaman web saat jendela tidak layar penuh | Halaman tidak responsif | Halaman menyesuaikan ukuran jendela | Adjust | Tinggi | Baru |
| U-14 | Lebar sidebar | Tetap 260 px (drag 220-360 tercatat P2 di FR-TAB-09) | Sidebar bisa diubah lebarnya | Enhance | Sedang | Baru |
| U-15 | Kelola cache dan riwayat | Hanya modal, tidak nyaman dipakai | Halaman tersendiri untuk cache dan riwayat | Enhance | Tinggi | Baru |
| U-16 | Picture in Picture | Ada lewat menu dan ⌥⌘P; tidak muncul sendiri | Kotak video kecil saat video diputar, seperti frame "Picture in picture" di Figma | Enhance | Rendah | Baru |
| U-17 | Developer mode | Hanya View Source; Web Inspector belum diaktifkan | Developer mode yang bisa dinyalakan atau dimatikan lewat flag | Enhance | Rendah | Baru |
| U-18 | Blokir iklan YouTube | Pemblokir bawaan sudah ada, iklan YouTube belum tertangani. Iklannya datang dari sumber yang sama dengan video, jadi daftar blokir saja kemungkinan tidak cukup | Iklan YouTube terblokir | Enhance | Rendah | Baru |
| U-19 | Ekstensi, termasuk ekstensi Chrome | Belum ada. WebKit menyediakan API ekstensi mulai macOS 15.4; banyak ekstensi Chrome mungkin bisa dimuat, tidak semua, dan tidak lewat tombol Chrome Web Store. Perlu uji coba | Bisa memasang ekstensi | Cek | Rendah (usulan) | Baru |
| U-20 | Sidebar hanya ikon | Sidebar hanya bisa tampil penuh atau disembunyikan | Saat ditarik sampai kecil, sidebar tinggal ikon (acuan: browser Search) | Enhance | Sedang (usulan) | Baru |
| U-21 | Sudut jendela saat tidak layar penuh | Radius sudut belum mengikuti jendela macOS Tahoe | Radius sudut aplikasi seperti di macOS Tahoe | Adjust | Sedang (usulan) | Baru |
| U-22 | Tombol Bookmarks di bawah sidebar | Ada | Dihapus | Adjust | Rendah (usulan) | Baru |
| U-23 | Tombol Downloads di sebelah address bar | Ada | Dihapus | Adjust | Rendah (usulan) | Baru |
| U-24 | Ikon profil | Profil hanya ditandai huruf awal namanya | Tiap profil bisa memakai ikon, dengan pilihan ikon yang menarik disediakan | Enhance | Sedang (usulan) | Baru |
| U-25 | Impor password | Impor hanya bookmark dan history; password hanya bisa ditambah satu per satu atau disimpan saat login | Password bisa diimpor saat onboarding dan dari Settings | Enhance | Sedang (usulan) | Baru |
| U-26 | Browser yang tidak bisa diimpor | Sebagian browser tidak muncul atau hanya bisa lewat file (rincian di bagian 3) | Dicek ulang; browser yang tidak bisa diimpor diperbaiki atau diberi keterangan | Cek | Sedang (usulan) | Baru |
| U-27 | Isi Settings | Sebagian pengaturan ada di tempat lain (rincian di bagian 3) | Settings memuat semua pengaturan, tetap sederhana dan mudah dipahami | Enhance | Sedang (usulan) | Baru |

## 2. Rancangan di Figma (belum dibuat di aplikasi)

Ada di page `lethe`, section **UI · Usulan Adjustment U-08–U-27**, frame bernama `Adjust / U-xx`. Keputusan rancangan dibuat oleh subagent Opus dan masih bisa diubah.

| ID | Rancangan |
|---|---|
| U-08 | Pil alamat link di kanan bawah area halaman |
| U-09 | Toast di kanan bawah, di atas pil alamat; maksimal 3; info dan sukses hilang setelah 5 detik, error menunggu ditutup |
| U-10 | Navigasi diam, isi bisa di-scroll, judul tetap di atas |
| U-11 | Daftar lengkap per kelompok. Baru: New Window, Reload Without Cache, Stop, Copy Page Link, Web Inspector, Hide Sidebar (⌃⌘S). Mengubah shortcut belum termasuk |
| U-12 | Favicon tetap tampil 50% saat tidur; tanpa favicon dipakai huruf pertama |
| U-13 | Halaman selalu mengisi kartu; ukuran jendela minimum 900×600 |
| U-14 | Tarik tepi sidebar, 220 sampai 360; klik dua kali kembali ke 260. Ditarik lebih kecil lagi masuk mode ikon (U-20) |
| U-15 | Halaman `lethe://history` dan `lethe://data` (cache, hapus data, data per situs) menggantikan modal. Ukuran ditampilkan sebagai total; per situs hanya jenis datanya |
| U-16 | Jendela Picture in Picture bawaan macOS, tombol di address bar, dan pilihan otomatis saat pindah tab. Tampilannya milik macOS, jadi tidak persis sama dengan frame lama. Mode otomatis perlu diuji dulu |
| U-17 | Switch "Developer mode" di General (bawaan mati), juga lewat flag `--developer` |
| U-18 | Switch "Block video ads on YouTube" di bawah pemblokir iklan |
| U-19 | Halaman Extensions: muat dari folder atau .zip, ikon di address bar; macOS 14 menampilkan keterangan tidak didukung |
| U-20 | Mode ikon selebar 84: tombol jendela, pin, tab, + , lalu Downloads, History, Settings dan avatar. Bookmarks dan semua teks disembunyikan; nama muncul sebagai tooltip. Tarik di bawah 180 masuk mode ikon, tarik lewat 140 kembali penuh. ⌘S berpindah penuh dan ikon; sembunyikan total pindah ke ⌃⌘S |
| U-21 | Pakai radius jendela bawaan Tahoe lewat toolbar kosong (perkiraan 26), kartu halaman 18; layar penuh 0 dan 12. Angkanya diukur dulu di aplikasi; bila toolbar kosong bermasalah, tetap radius bawaan (perkiraan 16) dengan kartu 8 |
| U-22 | Tombol dihapus. Bookmark Manager tetap lewat menu (⌥⌘B), command palette dan klik kanan judul "Bookmarks" di sidebar |
| U-23 | Tombol dihapus. Downloads tetap lewat ikon sidebar (dengan cincin progres), menu (⌘⇧J) dan baris baru di Page actions |
| U-24 | 16 ikon dan 8 warna, atau huruf awal (Aa). Dipilih dengan klik avatar di dialog New profile atau di Settings. Profil baru mendapat ikon orang dengan warna yang belum dipakai |
| U-25 | Impor dari file CSV di onboarding, halaman Passwords dan Settings > Import. Urutan: pratinjau jumlah, simpan ke Keychain, selesai dengan peringatan hapus file (Show in Finder, Move to Trash), atau gagal |
| U-26 | Tambah Vivaldi, Opera, Chromium, Chrome Beta dan Canary, Firefox, Zen, dan Safari Technology Preview. Hanya browser terpasang yang tampil; yang tidak bisa dibaca tampil redup dengan alasannya dan tombol "Choose exported file…"; tautan "Don't see your browser?" |
| U-27 | Kotak "Search settings"; urutan menu: General, Appearance, Sidebar & Tabs, Search, Privacy & Security, Sites (baru), Passwords, Profiles, Import (baru), Downloads, Extensions, Performance, Shortcuts, About. Sites berisi bawaan kamera, mikrofon, lokasi (Ask atau Block) dan zoom, serta daftar situs yang diubah dengan halaman rinciannya. Popover situs di address bar mendapat tautan "Site settings…" |

## 3. Catatan U-24 sampai U-27

Rancangannya ada di tabel bagian 2. Di bawah ini hasil pemeriksaan dan catatan teknis.

**U-25 Catatan impor password:**
- Dari file CSV hasil export browser asal. Disimpan ke Keychain untuk profil yang aktif; yang sudah ada dilewati.
- File CSV tidak disalin oleh Lethe. Sesudah impor, pengguna diingatkan menghapusnya karena isinya password yang terbaca.
- Membaca langsung dari data browser lain tanpa CSV perlu izin Keychain macOS dan lebih berisiko; tidak diusulkan untuk tahap pertama.
- Saat dikerjakan, PRD FR-BKM-05 (password di luar lingkup) ikut diubah.

**U-26 Hasil pemeriksaan impor** (dari kode dan keberadaan file di Mac ini; tombol di aplikasi tidak diklik):

| Browser | Keadaan |
|---|---|
| Dia, Brave | Bisa: bookmark dan history |
| Google Chrome | Di Mac ini hanya history, karena tidak ada file bookmark. Bookmark akun Google bisa tersimpan di file lain (`AccountBookmarks`) yang belum dibaca Lethe; file itu tidak ada di Mac ini, jadi belum diuji |
| Safari | Tidak bisa langsung: macOS menutup aksesnya. Harus export HTML dari Safari |
| Safari Technology Preview | Tidak ada di daftar, padahal terpasang di Mac ini |
| Microsoft Edge, Arc | Didukung, belum diuji dengan data asli |
| Firefox, Zen dan turunannya | Tidak didukung; hanya lewat file HTML |
| Vivaldi, Opera, Chromium, Chrome Beta dan Canary | Tidak ada di daftar |
| Orion dan lainnya | Hanya lewat file HTML |

Onboarding juga belum menawarkan impor per profil.

Catatan teknis: Firefox dan Zen perlu pembaca baru (`places.sqlite`); susunan folder Opera berbeda dari Chrome.

**U-27 Hasil pemeriksaan Settings:**
- Belum ada di Settings: impor dari browser lain, izin per situs (kamera, mikrofon, lokasi dan lainnya), pengecualian pemblokir per situs, zoom per situs.
- Lebar sidebar belum bisa diatur (U-14).
- Dua pengaturan tersimpan tetapi belum berpengaruh: `language` dan `suggestions`. Jangan ditampilkan sebelum berfungsi.
- Izin situs yang ada di aplikasi hanya kamera, mikrofon dan lokasi, jadi notifikasi, pop-up dan autoplay tidak dimasukkan.

## 4. Menunggu keputusan atau tindakan Anda

| ID | Yang dibutuhkan | Dampak bila belum ada | Prioritas | Status |
|---|---|---|---|---|
| KY-01 | Uji manual dengan mouse, keyboard dan VoiceOver, termasuk bookmark di sidebar, pin, impor per profil dan pindah profil | Bug yang hanya terlihat mata belum tertangkap | Tinggi | Baru |
| KY-02 | Nama repository publik (`LETHE_RELEASE_REPO`) | Pengecekan update tidak aktif | Sedang | Baru |
| KY-03 | Alamat email proyek untuk laporan crash | Draf laporan crash tanpa penerima | Sedang | Baru |
| KY-04 | Keputusan soal email penulis dan path lama di riwayat git, lalu push | Kode belum bisa dipublikasikan | Sedang | Baru |
| KY-05 | Akun Apple Developer untuk tanda tangan dan notarisasi | Aplikasi belum bisa dibagikan ke Mac lain tanpa peringatan | Sedang | Baru |
| KY-06 | `sudo purge`, sebuah Mac dengan macOS 14, dan pemeriksaan lewat proxy | Cold start, animasi 60 fps, dukungan macOS 14 dan lalu lintas jaringan belum diperiksa penuh | Rendah | Baru |
| KY-08 | Screenshot sidebar Dia bila ingin pin bisa dikelompokkan seperti di Dia | Grup pin belum dirancang | Rendah | Baru |

## 5. Ide setelah 1.0.0

Sengaja di luar lingkup saat ini (PRD bagian 9). Pindahkan ke bagian 1 bila ingin diprioritaskan.

- Spaces atau folder tab (grup pin)
- Pilihan impor per profil saat onboarding
- Impor cookie, tab terbuka dan extension dari browser lain
- Warna dan avatar profil mengikuti browser asal
- Sinkronisasi antar perangkat
- Tema terang dan pilihan warna aksen
- Reading mode
- Terjemahan halaman
- Pengaturan daftar filter pemblokir iklan
- Windows dan Linux
