# Lethe Browser: daftar adjust dan enhancement

Tanggal: 2026-12-11. Versi: 1.0.0. Daftar kerja: hal yang perlu dibetulkan (adjust), ditingkatkan (enhance) atau dicek. Item yang sudah selesai **tidak dihapus**; statusnya diganti menjadi `Selesai`. Catatan rinci ada di `06-PROGRESS-TRACKER.md` dan riwayat git.

**Cara pakai:** tulis temuan Anda di bagian 1, satu baris per hal, dengan bahasa bebas (nomor berikutnya U-28). Screenshot boleh dikirim lewat chat. Prioritas adalah usulan, silakan diubah.

- **Jenis:** `Adjust` (sudah ada, perlu dibetulkan), `Enhance` (ditambah atau ditingkatkan), `Cek` (belum pasti ada masalah)
- **Prioritas:** `Tinggi`, `Sedang`, `Rendah`
- **Status:** `Baru`, `Dikerjakan`, `Ditunda`, `Dibangun` (kode jadi, belum dicek manual), `Selesai` (diikuti hash commit)

## 1. Temuan Anda

| ID | Halaman atau fitur | Yang terjadi sekarang | Yang diinginkan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|---|
| U-08 | Alamat link saat kursor di atas link | Muncul di bagian atas. Penyebab belum diperiksa | Tampil di kanan bawah | Adjust | Tinggi | Selesai (`76c7d2f`) |
| U-09 | Notifikasi (toast) | Masih banyak bug; contoh kasus belum dicatat | Notifikasi tampil benar di semua keadaan | Adjust | Tinggi | Selesai (`e3148c1`, `fbb8d02`, `5053d6b`) |
| U-10 | Halaman Settings | Tidak bisa di-scroll | Semua isi Settings bisa dijangkau | Adjust | Tinggi | Selesai (`3d18d21`) |
| U-11 | Shortcut keyboard | Daftarnya belum lengkap; mengubah shortcut belum bisa | Shortcut lebih lengkap | Enhance | Rendah | Selesai |
| U-12 | Ikon tab yang sedang tidur | Favicon tidak tampil | Favicon tetap tampil saat tab tidur | Adjust | Tinggi | Selesai (`6ecee5f`) |
| U-13 | Isi halaman web saat jendela tidak layar penuh | Halaman tidak responsif | Halaman menyesuaikan ukuran jendela | Adjust | Tinggi | Dibangun (`0c9057a`), belum bisa direproduksi: cek manual (KY-01) |
| U-14 | Lebar sidebar | Tetap 260 px (drag 220-360 tercatat P2 di FR-TAB-09) | Sidebar bisa diubah lebarnya | Enhance | Sedang | Selesai (`600606b`, `fa73468`, `5ea76cb`, `d3c54ce`) |
| U-15 | Kelola cache dan riwayat | Hanya modal, tidak nyaman dipakai | Halaman tersendiri untuk cache dan riwayat | Enhance | Tinggi | Selesai (`fcc10ac`) |
| U-16 | Picture in Picture | Ada lewat menu dan ⌥⌘P; tidak muncul sendiri | Kotak video kecil saat video diputar, seperti frame "Picture in picture" di Figma | Enhance | Rendah | Selesai |
| U-17 | Developer mode | Hanya View Source; Web Inspector belum diaktifkan | Developer mode yang bisa dinyalakan atau dimatikan lewat flag | Enhance | Rendah | Selesai |
| U-18 | Blokir iklan YouTube | Pemblokir bawaan sudah ada, iklan YouTube belum tertangani. Iklannya datang dari sumber yang sama dengan video, jadi daftar blokir saja kemungkinan tidak cukup | Iklan YouTube terblokir | Enhance | Rendah | Selesai |
| U-19 | Ekstensi, termasuk ekstensi Chrome | Belum ada. WebKit menyediakan API ekstensi mulai macOS 15.4; banyak ekstensi Chrome mungkin bisa dimuat, tidak semua, dan tidak lewat tombol Chrome Web Store. Perlu uji coba | Bisa memasang ekstensi | Cek | Rendah (usulan) | Dikerjakan: spike selesai (bagian 3), halaman Extensions belum dibangun |
| U-20 | Sidebar hanya ikon | Sidebar hanya bisa tampil penuh atau disembunyikan | Saat ditarik sampai kecil, sidebar tinggal ikon (acuan: browser Search) | Enhance | Sedang (usulan) | Dibangun (`600606b`, `fa73468`, `5ea76cb`, `d3c54ce`): menu klik kanan tab dan popover profil di mode ikon belum dicek manual |
| U-21 | Sudut jendela saat tidak layar penuh | Radius sudut belum mengikuti jendela macOS Tahoe | Radius sudut aplikasi seperti di macOS Tahoe | Adjust | Sedang (usulan) | Dibangun (belum di-commit): layar penuh dan macOS di bawah 26 belum dicek |
| U-22 | Tombol Bookmarks di bawah sidebar | Ada | Dihapus | Adjust | Rendah (usulan) | Selesai (`600606b`) |
| U-23 | Tombol Downloads di sebelah address bar | Ada | Dihapus | Adjust | Rendah (usulan) | Selesai (`600606b`); cincin progres di ikon sidebar dibangun (`472e2f5`), belum dilihat saat unduhan berjalan |
| U-24 | Ikon profil | Profil hanya ditandai huruf awal namanya | Tiap profil bisa memakai ikon, dengan pilihan ikon yang menarik disediakan | Enhance | Sedang (usulan) | Selesai (`e55c19f`) |
| U-25 | Impor password | Impor hanya bookmark dan history; password hanya bisa ditambah satu per satu atau disimpan saat login | Password bisa diimpor saat onboarding dan dari Settings | Enhance | Sedang (usulan) | Dibangun (`2bd84e9`): impor sungguhan belum dicoba di aplikasi |
| U-26 | Browser yang tidak bisa diimpor | Sebagian browser tidak muncul atau hanya bisa lewat file (rincian di bagian 3) | Dicek ulang; browser yang tidak bisa diimpor diperbaiki atau diberi keterangan | Cek | Sedang (usulan) | Selesai (`bddcbb7`); Firefox, Zen, Vivaldi dan Opera belum dicoba dengan data asli (tidak terpasang di Mac ini) |
| U-27 | Isi Settings | Sebagian pengaturan ada di tempat lain (rincian di bagian 3) | Settings memuat semua pengaturan, tetap sederhana dan mudah dipahami | Enhance | Sedang (usulan) | Selesai (`766b898`, `eca5942`, zoom bawaan `689226a`) |

## 2. Rancangan di Figma

Ada di page `lethe`, section **UI · Usulan Adjustment U-08–U-27** (nama section menyebut yang sudah dibuat), frame bernama `Adjust / U-xx`. Keputusan rancangan dibuat oleh subagent Opus dan masih bisa diubah.

| ID | Rancangan |
|---|---|
| U-08 | Pil alamat link di kanan bawah area halaman |
| U-09 | Toast di kanan bawah, di atas pil alamat; maksimal 3; info dan sukses hilang setelah 5 detik, error menunggu ditutup |
| U-10 | Navigasi diam, isi bisa di-scroll, judul tetap di atas |
| U-11 | Selesai: Settings > Shortcuts kini daftar lengkap dalam 3 kelompok (Windows and tabs, Page, Lethe). Baru di menu: New Window (⌘N), Reload Without Cache (⌘⇧R), Stop (⌘.), Copy Page Link (⌘⇧C). Hide Sidebar tetap ⌘S (keputusan pengguna); Web Inspector ikut U-17. Mengubah shortcut belum termasuk |
| U-12 | Favicon tetap tampil 50% saat tidur; tanpa favicon dipakai huruf pertama |
| U-13 | Halaman selalu mengisi kartu; ukuran jendela minimum 900×600 |
| U-14 | Tarik tepi sidebar, 220 sampai 360; klik dua kali kembali ke 260. Ditarik lebih kecil lagi masuk mode ikon (U-20) |
| U-15 | Halaman `lethe://history` dan `lethe://data` (cache, hapus data, data per situs) menggantikan modal. Ukuran ditampilkan sebagai total; per situs hanya jenis datanya |
| U-16 | Selesai: tombol Picture in Picture di address bar, muncul hanya saat halaman yang dibuka memutar suara (memakai status audio tab, jadi video tanpa suara tidak memunculkannya). Switch "Picture in Picture when switching tabs" di Settings > Sidebar & Tabs (bawaan mati, `sidebar.auto_pip`): video yang diputar pindah ke jendela PiP macOS saat pindah tab, dan kembali saat tab itu dibuka lagi (hanya PiP yang dibuka Lethe). Belum diuji dengan video sungguhan |
| U-17 | Selesai: switch "Developer mode" di Settings > General (bawaan mati, disimpan `general.developer_mode`), atau untuk satu kali jalan lewat `--developer`. Saat menyala semua tab bisa diinspeksi (isInspectable dan developerExtrasEnabled, juga tab yang sudah terbuka) dan View > Web Inspector (⌥⌘I) membuka inspector; saat mati menu itu nonaktif. Memakai fitur `devtools` wry (API privat WebKit untuk membuka inspector) |
| U-18 | Selesai: switch "Block video ads on YouTube" di Privacy & Security, di bawah "Block trackers and ads" (bawaan nyala, hanya bekerja bila pemblokir nyala, `privacy.block_youtube_ads`). Skrip halaman di youtube.com membuang data iklan dari data pemutar (adPlacements, playerAds, adSlots), menyembunyikan slot iklan, dan melewati iklan yang tetap muncul. Switch berlaku untuk tab yang terbuka tanpa reload. YouTube sering mengubah caranya, jadi perlu dicek berkala. Belum diuji dengan iklan sungguhan |
| U-19 | Halaman Extensions: muat dari folder atau .zip, ikon di address bar; macOS 14 menampilkan keterangan tidak didukung |
| U-20 | Mode ikon selebar 84: tombol jendela, pin, tab, + , lalu Downloads, History, Settings dan avatar. Bookmarks dan semua teks disembunyikan; nama muncul sebagai tooltip. Rancangan awal: tarik di bawah 180 masuk mode ikon, tarik lewat 140 kembali penuh; yang dibangun: sidebar mengikuti mouse dan menetap saat dilepas (lihat catatan di bagian 3). Usulan ⌘S berpindah penuh/ikon dan ⌃⌘S untuk sembunyi ditolak (keputusan Kay, 15 Desember): ⌘S tetap menyembunyikan dan menampilkan sidebar; mode ikon hanya lewat tarikan |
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
- Dibangun 2026-12-15 (`2bd84e9`): ekspor Chrome, Safari, Firefox, Bitwarden dan 1Password dibaca dari judul kolomnya; hanya alamat HTTPS atau HTTP lokal yang diambil. Pratinjau menyebut jumlah yang disimpan, yang sudah ada, dan baris yang dilewati; Import menyimpan ke Keychain profil aktif. Show in Finder dan Move to Trash hanya berlaku untuk file yang baru diimpor (Move to Trash memindahkan ke `~/.Trash`, hanya untuk file di folder home). Tersedia di Settings > Import, Settings > Passwords, halaman Passwords dan onboarding. Pembaca CSV diuji dengan unit test; impor sungguhan dan tampilan dialognya belum dicoba di aplikasi. PRD FR-BKM-05 belum diubah.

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

**U-26 Yang dibangun (2026-12-15, `bddcbb7`):** Vivaldi, Opera, Opera GX, Chromium, Chrome Beta dan Canary ditambahkan (Opera: folder datanya adalah profilnya). Firefox, Zen, LibreWolf dan Floorp dibaca dari `places.sqlite` tiap profil (disalin dulu): toolbar menjadi tingkat atas, Bookmarks Menu, Other dan Mobile menjadi folder, riwayat 90 hari ikut. Safari Technology Preview diperlakukan seperti Safari. Browser yang dikunci macOS tampil redup dengan tombol "Choose exported file…"; Settings > Import punya baris "Don't see your browser?". Hanya browser yang terpasang yang tampil. Dicek di aplikasi: Safari dan Safari Technology Preview redup dengan tombol file. Diuji lewat unit test: pembaca Firefox (bookmark, folder, riwayat) dan penemuan Opera, Zen, Safari Technology Preview. Belum: bookmark akun Google Chrome (`AccountBookmarks`).

**U-27 Yang dibangun (2026-12-15, dicek di aplikasi):** kotak "Search settings" (baris yang cocok dari semua bagian, bisa diubah langsung di hasil; Esc mengosongkan). Urutan menu: General, Appearance, Sidebar & Tabs, Search, Privacy & Security, Sites, Passwords, Profiles, Import, Downloads, Extensions, Performance, Shortcuts, About. Passwords punya bagian sendiri. Sites: bawaan kamera, mikrofon, lokasi (Ask atau Block, disimpan di `[sites]` `settings.toml`; jawaban situs sendiri tetap menang), daftar situs dengan jawaban, zoom atau pengecualian blocker, dan halaman rincian per situs (ubah izin, reset zoom, blocker, lupakan situs). Popover situs punya tautan "Site settings…". Import: semua browser di Mac ini seperti di onboarding, pilihan riwayat, dan Backup (pindah dari Profiles). Zoom bawaan untuk semua situs menyusul (lihat di bawah). Belum: tautan "Site settings…" dan impor sungguhan belum dicoba di aplikasi; harness `m3_m4_verify` disesuaikan tetapi belum dijalankan.

**U-27 Hasil pemeriksaan Settings:**
- Belum ada di Settings: impor dari browser lain, izin per situs (kamera, mikrofon, lokasi), pengecualian pemblokir per situs, zoom per situs.
- Lebar sidebar belum bisa diatur (U-14). Sudah dibangun 2026-12-15, tetapi belum ada pengaturannya di Settings.
- Dua pengaturan tersimpan tetapi belum berpengaruh: `language` dan `suggestions`. Jangan ditampilkan sebelum berfungsi.
- Izin situs yang ada di aplikasi hanya kamera, mikrofon dan lokasi, jadi notifikasi, pop-up dan autoplay tidak dimasukkan.

**Catatan pengerjaan U-14 dan U-20 (2026-12-14 sampai 2026-12-15, dicek di aplikasi):**
- Tepi kanan sidebar bisa ditarik. Selama ditarik, sidebar mengikuti mouse dari 84 sampai 360 tanpa lompatan; tampilan berganti antara ikon dan nama saat lebar yang tergambar melewati 150. Saat dilepas: di bawah 150 menetap di mode ikon (84), selain itu di 220 sampai 360, dengan geseran singkat (makin pendek jaraknya makin cepat, paling lama 220 ms, perlahan di awal dan akhir). Keputusan Kay, 15 Desember: transisi mengikuti tarikan mouse, bukan melompat atau beranimasi sendiri di tengah tarikan.
- Klik dua kali kembali ke 260; keyboard: panah kiri/kanan, Home = ikon, End = 360, Enter = 260 (keduanya dengan geseran). Dengan "Reduce motion" macOS, perpindahan langsung tanpa geseran.
- Lebar disimpan di `settings.toml` (`appearance.sidebar_width`; 84 berarti mode ikon) saat tarikan dilepas, dan berlaku untuk semua jendela. Dicek: lebar 260 tetap setelah Lethe dibuka ulang.
- Lebar digambar setelah Rust memindahkan view (Rust mengirim balik lebar yang dipakainya), sehingga tepi sidebar dan halaman di sebelahnya bergerak di frame yang sama. Selama tarikan atau geseran, Rust menerima lebar 84 sampai 360; yang disimpan hanya 84 atau 220 sampai 360.
- Footer: tombol Downloads, History dan Settings tidak menyusut; chip profil yang mengecil dan namanya terpotong (…). Dicek di lebar 220, 260 dan mode ikon.
- Dicek di aplikasi: dari mode ikon ditarik ke 170 lalu dilepas menetap di 220; dari 220 ditarik ke 130 masuk mode ikon; klik dua kali kembali ke 260. Gerakan di tengah tarikan belum dicek mata (terlalu cepat untuk screenshot).
- Menu klik kanan tab dan popover profil di mode ikon membuka di samping sidebar; selama terbuka, view sidebar memakai seluruh jendela.
- Keputusan Kay, 15 Desember: ⌘S tetap menyembunyikan dan menampilkan sidebar, dan mode ikon hanya bisa dicapai dengan menarik tepi sidebar. Usulan rancangan (⌘S berpindah penuh/ikon, ⌃⌘S untuk sembunyi) tidak dibangun.
- Pembaruan versi di banner update disembunyikan di mode ikon.

**Catatan pengerjaan U-22 dan U-23 (2026-12-15):** tombol Bookmarks di footer sidebar dan tombol Downloads di toolbar (juga salinannya di toolbar saat sidebar tersembunyi) dihapus. Bookmark Manager dibuka lewat menu (⌥⌘B), command palette, atau klik kanan judul "Bookmarks" > "Open Bookmark Manager". Downloads lewat ikon di sidebar, menu (⌘⇧J), dan baris baru "Downloads" di Page actions. Cincin progres di ikon Downloads sidebar dibangun 2026-12-15 (`472e2f5`): terisi sesuai byte yang diterima, berputar bila ukuran tidak diketahui, hilang dua detik setelah progres terakhir; belum dilihat saat unduhan berjalan.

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

**U-27 zoom bawaan (2026-12-15):** Settings > Sites > Zoom > "Default zoom" (50–300%, bawaan 100%, `[sites] default_zoom`). Situs tanpa zoom sendiri mengikutinya, juga tab yang sudah terbuka. Zoom yang sama dengan bawaan tidak disimpan, jadi situs itu ikut bila bawaan diubah; 100% pada situs tetap tersimpan bila bawaan bukan 100%. Tombol reset (popover situs, Page actions, rincian situs) kembali ke zoom bawaan. Dicek: build dan tes. Belum dicek di aplikasi.

**U-15 lebar minimum (belum di-commit):** halaman Bookmarks terpotong di jendela 720 pt. Kolom folder kini menyusut (140 sampai 240) dan menu Import boleh turun baris. Cek: `FR-BKM-02-NARROW-PAGE` di `m3_m4_verify`. Alamat `lethe://history`, `data`, `bookmarks`, `archived`, `tasks` dan `passwords` yang diketik di address bar atau palette kini membuka halamannya.

**U-13 catatan:** rancangan menyebut jendela minimum 900×600, sedangkan kode memakai 720×480 agar bisa ditempel di setengah layar 1440 pt.

**U-21 Yang dibangun (belum di-commit):** hanya macOS 26 ke atas. Toolbar kosong `unified` memberi radius jendela 26 (diukur), kartu halaman 18, layar penuh kembali 12 dengan toolbar disembunyikan. Tombol jendela tetap di posisi PRD §13.4. Cek: `WINDOW-CORNERS-AND-BUTTONS`, `TITLE-BAR-AREA-TAKES-CLICKS`, `CARD-RADIUS-IN-THE-CHROME` di `layout_verify`.

**U-19 hasil spike (macOS 26.7.1, di luar repo):** `WKWebExtension` memuat ekstensi Manifest V3 buatan sendiri; content script dan pesan ke service worker jalan. Syaratnya: aplikasi mengimplementasikan `WKWebExtensionTab` dan `WKWebExtensionWindow` (tanpa itu pesan gagal "Tab not found"), dan `hasAccessToPrivateData` untuk tab dengan data store non-persistent. `browser.*` dicek; `chrome.*` dengan callback dan ekstensi sungguhan dari Chrome belum dicoba.
