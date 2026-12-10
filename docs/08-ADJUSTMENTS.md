# Lethe Browser: daftar adjust dan enhancement

Tanggal: 2026-12-10. Versi: 1.0.0. Daftar kerja untuk hal yang perlu dibetulkan (adjust), ditingkatkan (enhance) atau dicek. Status resmi persyaratan dan defect tetap di `06-PROGRESS-TRACKER.md`.

**Cara pakai:** tulis temuan Anda di bagian 1, satu baris per hal, dengan bahasa bebas. Screenshot boleh dikirim lewat chat. Prioritas di bagian 2 sampai 4 adalah usulan, silakan diubah.

- **Jenis:** `Adjust` (sudah ada, perlu dibetulkan), `Enhance` (ditambah atau ditingkatkan), `Cek` (belum pasti ada masalah)
- **Prioritas:** `Tinggi`, `Sedang`, `Rendah`
- **Status:** `Baru`, `Dikerjakan`, `Selesai`, `Ditunda`

## 1. Temuan Anda

| ID | Halaman atau fitur | Yang terjadi sekarang | Yang diinginkan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|---|
| U-01 | Alamat internal antarmuka | `lethe://chrome` terbaca seperti Google Chrome | Nama lain: sekarang `lethe://ui` | Adjust | Rendah | Selesai |
| U-02 | Berat saat dipakai | CPU tidak tenang saat diam; semua tab tetap aktif 30 menit | Lebih ringan: CPU diam turun, maksimal 4 tab latar aktif (8 situs: 1.066 menjadi 553 MB setelah 7 menit) | Enhance | Sedang | Selesai |
| U-03 | Impor dari browser lain | Tidak ada yang terimpor: Dia dan Brave tidak ada di pilihan, Safari ditolak macOS | Semua browser di Mac ini bisa dipilih, atau dari file HTML | Perbaikan | Tinggi | Selesai |
| U-04 | Browser default | Tombol hanya membuka System Settings | Lethe bisa dijadikan browser default | Perbaikan | Tinggi | Selesai, konfirmasi macOS belum dicoba |
| U-05 | Bookmark hasil impor | Bookmark tidak terlihat di Lethe: tidak ada tombol menuju halamannya | Bookmark mudah dibuka dari jendela utama | Perbaikan | Tinggi | Selesai |
| U-06 | Pin dan bookmark seperti Dia | Pin hilang saat ditutup; folder bookmark hasil impor jadi satu tingkat dan tidak ada di sidebar | Folder bertingkat di sidebar; pin tetap ada saat ditutup | Fitur | Tinggi | Selesai |
| U-07 | Impor profil browser lain | Semua profil Dia tercampur ke satu profil Lethe | Satu profil Lethe per profil Dia, dengan bookmark masing-masing | Fitur | Tinggi | Selesai |

## 2. Tampilan dan pemakaian

| ID | Item | Keterangan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|
| UI-01 | Ikon situs pada tab yang dipulihkan | Ikon diunduh tanpa cookie, disimpan bersama sesi, tidak disimpan untuk jendela privat | Enhance | Sedang | Selesai |
| UI-02 | Strip gelap di sisi kanan halaman terang | Penyebab: halaman tanpa latar sendiri menampilkan warna gelap jendela. Sekarang putih | Cek | Sedang | Selesai |
| UI-03 | Tanda untuk tab yang sedang tidur | Ikon diredupkan, label dan tooltip menyebut asleep | Enhance | Sedang | Selesai |
| UI-04 | Pembukaan pertama command palette lambat | Palette digambar sekali tanpa terlihat setelah start: pembukaan pertama sekitar 40 ms | Enhance | Rendah | Selesai |
| UI-05 | Tampilan YouTube | Dipotret tanpa layar: YouTube dan Google tampil versi sekarang. Tidak dibandingkan berdampingan dengan Safari | Cek | Tinggi | Selesai |
| UI-06 | Login akun Google | Login berhasil, dicoba sendiri oleh Anda pada 2026-12-10 | Cek | Tinggi | Selesai |
| UI-07 | Animasi sidebar | Sidebar yang muncul dari tepi: 60 fps, frame terlama 19 ms (build debug, tanpa layar) | Cek | Rendah | Selesai |

## 3. Teknis

| ID | Item | Keterangan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|
| TK-01 | Suara yang tidak terdeteksi | Diuji: Web Audio dan frame situs lain ternyata terdeteksi. Catatan lama di dokumen salah | Enhance | Sedang | Selesai |
| TK-02 | Tidur tab saat memori sempit | Mac ini sering di level warning. Aturan diperlunak agar tab tidak langsung ditidurkan semua; perubahan level tidak bisa dipicu (butuh root) | Cek | Rendah | Selesai |
| TK-03 | Impor riwayat dari browser lain | Chrome asli: 15 dari 17 alamat (2 terlalu panjang). Arc tidak punya riwayat di Mac ini; Safari butuh Full Disk Access | Cek | Sedang | Selesai |
| TK-04 | Uji `menu_verify` kadang gagal | Uji sekarang menunggu halaman siap, bukan jeda tetap | Adjust | Rendah | Selesai |
| TK-05 | Data sisa uji otomatis | 41 MB dipindah ke Trash (folder Lethe-test-data-2026-12-10). Akan muncul lagi bila uji dijalankan | Adjust | Rendah | Selesai |

## 4. Menunggu keputusan atau tindakan Anda

| ID | Yang dibutuhkan | Dampak bila belum ada | Prioritas | Status |
|---|---|---|---|---|
| KY-01 | Uji manual aplikasi, termasuk keyboard dan VoiceOver | Bug yang hanya terlihat mata belum tertangkap | Tinggi | Baru |
| KY-02 | Nama repository publik (`LETHE_RELEASE_REPO`) | Pengecekan update tidak aktif | Sedang | Baru |
| KY-03 | Alamat email proyek untuk laporan crash | Draf laporan crash tanpa penerima | Sedang | Baru |
| KY-04 | Keputusan soal email penulis dan path lama di riwayat git, lalu push | Kode belum bisa dipublikasikan | Sedang | Baru |
| KY-05 | Akun Apple Developer untuk tanda tangan dan notarisasi | Aplikasi belum bisa dibagikan ke Mac lain tanpa peringatan | Sedang | Baru |
| KY-06 | `sudo purge` dan sebuah Mac dengan macOS 14 | Cold start dan dukungan macOS 14 belum diukur | Rendah | Baru |
| KY-07 | Hapus Cora (sudah diizinkan) | Selesai: aplikasi dan data dipindah ke Trash (folder Cora-2026-12-10), masih bisa dikembalikan | Rendah | Selesai |

## 5. Ide setelah 1.0.0

Sengaja di luar lingkup saat ini (PRD bagian 9). Pindahkan ke bagian 1 bila ingin diprioritaskan.

- Spaces atau folder tab (grup pin)
- Ekstensi
- Sinkronisasi antar perangkat
- Tema terang dan pilihan warna aksen
- Reading mode
- Terjemahan halaman
- Pengaturan daftar filter pemblokir iklan
- Windows dan Linux
