# Lethe Browser: daftar adjust dan enhancement

Tanggal: 2026-12-10. Versi: 1.0.0. Daftar kerja untuk hal yang perlu dibetulkan (adjust), ditingkatkan (enhance) atau dicek. Status resmi persyaratan dan defect tetap di `06-PROGRESS-TRACKER.md`.

**Cara pakai:** tulis temuan Anda di bagian 1, satu baris per hal, dengan bahasa bebas. Screenshot boleh dikirim lewat chat. Prioritas di bagian 2 sampai 4 adalah usulan, silakan diubah.

- **Jenis:** `Adjust` (sudah ada, perlu dibetulkan), `Enhance` (ditambah atau ditingkatkan), `Cek` (belum pasti ada masalah)
- **Prioritas:** `Tinggi`, `Sedang`, `Rendah`
- **Status:** `Baru`, `Dikerjakan`, `Selesai`, `Ditunda`

## 1. Temuan Anda

| ID | Halaman atau fitur | Yang terjadi sekarang | Yang diinginkan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|---|
| U-01 | | | | | | Baru |
| U-02 | | | | | | Baru |
| U-03 | | | | | | Baru |
| U-04 | | | | | | Baru |
| U-05 | | | | | | Baru |

## 2. Tampilan dan pemakaian

| ID | Item | Keterangan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|
| UI-01 | Ikon situs pada tab yang dipulihkan | Setelah Lethe dibuka lagi, tab yang belum dimuat hanya berikon bola dunia. Ikon situs tidak disimpan bersama sesi (terlihat di screenshot, sesuai kode) | Enhance | Sedang | Baru |
| UI-02 | Strip gelap di sisi kanan halaman terang | Terlihat di screenshot google.com. Dugaan: jalur scrollbar mengikuti tema gelap jendela. Penyebab belum dicek | Cek | Sedang | Baru |
| UI-03 | Tanda untuk tab yang sedang tidur | Aplikasi tahu tab mana yang tidur, tetapi sidebar tidak menandainya | Enhance | Sedang | Baru |
| UI-04 | Pembukaan pertama command palette lambat | 112 sampai 500 ms (sekali 1,3 s) di uji tanpa layar; target 100 ms. Pembukaan berikutnya sekitar 20 ms | Enhance | Rendah | Baru |
| UI-05 | Tampilan YouTube | Bandingkan dengan Safari. Identitas browser sudah diperbaiki (DEF-21), hasil visualnya belum dilihat | Cek | Tinggi | Baru |
| UI-06 | Login akun Google | Pastikan login berhasil setelah perbaikan identitas browser. Belum diuji | Cek | Tinggi | Baru |
| UI-07 | Animasi sidebar | Target 60 fps belum diukur | Cek | Rendah | Baru |

## 3. Teknis

| ID | Item | Keterangan | Jenis | Prioritas | Status |
|---|---|---|---|---|---|
| TK-01 | Suara yang tidak terdeteksi | Suara dari Web Audio saja atau dari frame situs lain tidak dikenali, sehingga tab bisa ditidurkan saat bersuara | Enhance | Sedang | Baru |
| TK-02 | Tidur tab saat memori sempit | Pilihan tabnya sudah diuji, tekanan memori sungguhan belum pernah dipicu | Cek | Rendah | Baru |
| TK-03 | Impor riwayat dari browser lain | Baru diuji dengan data contoh, belum dengan data Chrome, Arc atau Safari asli | Cek | Sedang | Baru |
| TK-04 | Uji `menu_verify` kadang gagal | Satu pemeriksaan bergantung pada jeda waktu tetap; gagal sekali lalu lulus 6 kali | Adjust | Rendah | Baru |
| TK-05 | Data sisa uji otomatis | Ada folder data uji bernama `test.lethe.*` dan sejenisnya di `~/Library/WebKit` dan `~/Library/Caches`. Penghapusan menunggu izin Anda | Adjust | Rendah | Baru |

## 4. Menunggu keputusan atau tindakan Anda

| ID | Yang dibutuhkan | Dampak bila belum ada | Prioritas | Status |
|---|---|---|---|---|
| KY-01 | Uji manual aplikasi, termasuk keyboard dan VoiceOver | Bug yang hanya terlihat mata belum tertangkap | Tinggi | Baru |
| KY-02 | Nama repository publik (`LETHE_RELEASE_REPO`) | Pengecekan update tidak aktif | Sedang | Baru |
| KY-03 | Alamat email proyek untuk laporan crash | Draf laporan crash tanpa penerima | Sedang | Baru |
| KY-04 | Keputusan soal email penulis dan path lama di riwayat git, lalu push | Kode belum bisa dipublikasikan | Sedang | Baru |
| KY-05 | Akun Apple Developer untuk tanda tangan dan notarisasi | Aplikasi belum bisa dibagikan ke Mac lain tanpa peringatan | Sedang | Baru |
| KY-06 | `sudo purge` dan sebuah Mac dengan macOS 14 | Cold start dan dukungan macOS 14 belum diukur | Rendah | Baru |
| KY-07 | Izin menghapus `~/Library/Application Support/Cora` | Data aplikasi dengan nama lama masih ada di disk | Rendah | Baru |

## 5. Ide setelah 1.0.0

Sengaja di luar lingkup saat ini (PRD bagian 9). Pindahkan ke bagian 1 bila ingin diprioritaskan.

- Spaces atau folder tab
- Ekstensi
- Sinkronisasi antar perangkat
- Tema terang dan pilihan warna aksen
- Reading mode
- Terjemahan halaman
- Pengaturan daftar filter pemblokir iklan
- Windows dan Linux
