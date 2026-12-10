# Lethe Browser: daftar adjust dan enhancement

Tanggal: 2026-12-11. Versi: 1.0.0. Daftar kerja untuk hal yang **belum selesai**: perlu dibetulkan (adjust), ditingkatkan (enhance) atau dicek. Item yang sudah selesai dihapus dari sini; catatannya ada di `06-PROGRESS-TRACKER.md` dan riwayat git.

**Cara pakai:** tulis temuan Anda di bagian 1, satu baris per hal, dengan bahasa bebas (nomor berikutnya U-20). Screenshot boleh dikirim lewat chat. Prioritas adalah usulan, silakan diubah.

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

## 2. Menunggu keputusan atau tindakan Anda

| ID | Yang dibutuhkan | Dampak bila belum ada | Prioritas | Status |
|---|---|---|---|---|
| KY-01 | Uji manual dengan mouse, keyboard dan VoiceOver, termasuk bookmark di sidebar, pin, impor per profil dan pindah profil | Bug yang hanya terlihat mata belum tertangkap | Tinggi | Baru |
| KY-02 | Nama repository publik (`LETHE_RELEASE_REPO`) | Pengecekan update tidak aktif | Sedang | Baru |
| KY-03 | Alamat email proyek untuk laporan crash | Draf laporan crash tanpa penerima | Sedang | Baru |
| KY-04 | Keputusan soal email penulis dan path lama di riwayat git, lalu push | Kode belum bisa dipublikasikan | Sedang | Baru |
| KY-05 | Akun Apple Developer untuk tanda tangan dan notarisasi | Aplikasi belum bisa dibagikan ke Mac lain tanpa peringatan | Sedang | Baru |
| KY-06 | `sudo purge`, sebuah Mac dengan macOS 14, dan pemeriksaan lewat proxy | Cold start, animasi 60 fps, dukungan macOS 14 dan lalu lintas jaringan belum diperiksa penuh | Rendah | Baru |
| KY-08 | Screenshot sidebar Dia bila ingin pin bisa dikelompokkan seperti di Dia | Grup pin belum dirancang | Rendah | Baru |

## 3. Ide setelah 1.0.0

Sengaja di luar lingkup saat ini (PRD bagian 9). Pindahkan ke bagian 1 bila ingin diprioritaskan.

- Spaces atau folder tab (grup pin)
- Pilihan impor per profil saat onboarding
- Impor password, cookie, tab terbuka dan extension dari browser lain
- Warna dan avatar profil mengikuti browser asal
- Sinkronisasi antar perangkat
- Tema terang dan pilihan warna aksen
- Reading mode
- Terjemahan halaman
- Pengaturan daftar filter pemblokir iklan
- Windows dan Linux
