# lalin

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

Pemantau lalu lintas jaringan ringan untuk Windows, ditulis dengan Rust.
Menampilkan kecepatan unduh dan unggah secara langsung, serta rekap pemakaian
harian dan bulanan, dengan filter paket ala [Sniffnet](https://github.com/GyulyVGC/sniffnet).

Ada dua program dalam satu repositori:

| | **lalin** | **lalin-slint** |
|---|---|---|
| Bentuk | terminal (cmd / Windows Terminal) | widget desktop kecil |
| Tampilan | grafik batang, tabel 10 koneksi, rekap | grafik batang, rekap |
| Pemakaian RAM | sekitar 2,5 MB (hasil pengukuran) | lebih besar karena jendela grafis (tanpa GPU) |
| Cara mendapatkan | halaman **Releases** (otomatis) | tab **Actions** (manual) |
| Folder | `src/` (di akar repositori) | `lalin-slint/` |

Gaya grafiknya terinspirasi NetTraffic dan warnanya terinspirasi
[blip](https://github.com/picogeeks/blip). Proyek ini bukan bagian dari ketiganya.

## Kebutuhan

- Windows 10 atau 11
- [Npcap](https://npcap.com/) dengan opsi **WinPcap API-compatible Mode** tercentang
- Disarankan menjalankan sebagai Administrator

## Mengunduh

**lalin:** buka **Releases** di repositori ini dan unduh `lalin-vX.Y.Z-windows.zip`.
Release dibuat otomatis oleh GitHub Actions setiap kali versi baru dikompilasi.

**lalin-slint:** buka tab **Actions → build-slint → Run workflow**. Setelah selesai,
unduh artifact `lalin-slint-windows` (berisi `lalin-slint.exe` dan lisensi font).

## Filter paket

Kedua program menanyakan filter saat dibuka. Filter memakai sintaks BPF (seperti
tcpdump) dan bisa digabung dengan `and`, `or`, `not`, serta tanda kurung.

| Ketik | Artinya |
|---|---|
| *(Enter)* | filter bawaan: `not 192.168.1.1:5555` |
| `semua` | tanpa filter |
| `help` | tampilkan bantuan dan contoh |
| `not 192.168.1.1:5555` | semua kecuali satu IP dan port |
| `not 192.168.1.1` | semua kecuali satu perangkat |
| `port 443` | hanya port 443 |
| `not 10.0.0.5:80 and not port 53` | gabungan beberapa pengecualian |

Penulisan singkat `IP:port` hanya untuk IPv4. Untuk mengecualikan beberapa hal
sekaligus, gabungkan dengan `and`, bukan `or`.

## lalin (terminal)

### Fitur

- Grafik batang bertumpuk 60 detik terakhir: merah = unggah, hijau = unduh,
  kuning = puncak total. Sumbu pindah otomatis antara kB/s dan MB/s.
- Tabel 10 koneksi teratas (protokol, alamat lokal, alamat remote, unduh, unggah).
  Koneksi yang diam lebih dari 10 menit dihapus dari daftar.
- Rekap **Hari ini** dan **Bulan ini**.
- Tampilan berwarna, tanpa berkedip.

### Cara memakai

```
lalin.exe                          pilih adapter otomatis, lalu tanya filter
lalin.exe -l                       tampilkan daftar adapter beserta nomornya
lalin.exe 3                        pakai adapter nomor 3
lalin.exe 3 "not 192.168.1.1:5555" adapter 3 dan filter ini (tanpa tanya)
lalin.exe --version                tampilkan nomor versi
```

Nama berkas hasil unduhan memuat versi, misalnya `lalin-v0.4.0.exe`. Tekan **Ctrl+C** untuk keluar.

## lalin-slint (widget desktop)

### Fitur

- Jendela kecil tanpa bingkai, selalu di atas jendela lain, tanpa GPU.
- Grafik, nilai kecepatan saat ini, dan rekap Hari ini / Bulan ini dari data sungguhan.
- Font JetBrains Mono, ukuran huruf bisa diubah.
- Tidak membuka jendela terminal.

### Kontrol

| Aksi | Fungsi |
|---|---|
| Seret di mana saja | geser jendela |
| Seret titik-titik di pojok kanan bawah | ubah ukuran jendela |
| **Ctrl + scroll** | perbesar atau perkecil huruf (0,6x sampai 2,4x) |
| **Klik kanan** | menu: **Filter**, **Pilih data riwayat**, **Tutup** |

Kotak filter muncul setiap program dibuka, berisi filter terakhir yang dipakai.
Menu **Pilih data riwayat** membuka dialog untuk memilih berkas CSV riwayat.

### Pengaturan

Disimpan otomatis di `lalin_settings.ini` di folder program:

```
font_scale=1.0
width=360
height=280
history=C:\data\lalin_usage.csv
filter=not 192.168.1.1:5555
adapter=
```

Isi `adapter` dengan nomor adapter (lihat `lalin.exe -l`) bila adapter yang dipilih
otomatis salah. Pesan galat penangkapan paket tampil merah di pojok kanan atas jendela.

## Riwayat pemakaian

Rekap Hari ini dan Bulan ini disimpan di berkas CSV di folder program, satu baris per hari:

```
2026-12-22,61900000,5600000     (tanggal, byte unduh, byte unggah)
```

- Nama berkas: `lalin_usage.csv`. Bila belum ada tetapi `netmon_usage.csv` (nama lama) ada,
  berkas lama dipakai (lalin mengganti namanya otomatis).
- Hari ini kembali ke nol pukul 00.00 dan Bulan ini dihitung sejak tanggal 1, mengikuti jam komputer.
- Hanya lalu lintas **saat program berjalan** dan **lolos filter** yang dihitung.
- **Jangan jalankan lalin dan lalin-slint bersamaan pada berkas riwayat yang sama.** Keduanya menulis
  ke berkas itu dan akan saling menimpa. Di lalin-slint, pakai **Pilih data riwayat** untuk memberi
  berkas terpisah.

## Catatan penting

- Angka mengikuti adapter yang dipilih dan bisa berbeda dari kuota penyedia internet.
- Satuan adalah megabyte per detik (MB/s), bukan megabit (Mbps).
- Beberapa detik terakhir (sekitar 5 detik) bisa tidak tersimpan jika program ditutup paksa.

## Menerbitkan versi baru

Nomor versi diatur di satu tempat per program, tanpa mengubah `Cargo.toml`:

| Program | Berkas | Baris |
|---|---|---|
| lalin | `src/main.rs` | `const VERSION: &str = "0.4.0";` |
| lalin-slint | `lalin-slint/src/lib.rs` | `pub const VERSION: &str = "0.2.0";` |

- **lalin:** ubah angkanya lalu commit. GitHub Actions menamai hasilnya `lalin-vX.Y.Z.exe`
  dan membuat Release `vX.Y.Z`. Kode commit tampil di judul program.
- **lalin-slint:** ubah angkanya, lalu jalankan **build-slint** secara manual. Nomor versi juga
  tertanam di properti berkas `.exe`.

## Struktur repositori

```
.github/workflows/build.yml     kompilasi lalin + Release otomatis
.github/workflows/slint.yml     kompilasi lalin-slint (manual)
src/main.rs, Cargo.toml         lalin (terminal)
lalin-slint/
  Cargo.toml, build.rs
  src/lib.rs, src/main.rs
  ui/app.slint                  tampilan
  assets/lalin.ico, lalin-icon.svg
```

## Kompilasi sendiri (opsional)

Butuh Rust terbaru, C++ Build Tools, dan [Npcap SDK](https://npcap.com/#download). Arahkan variabel
`LIB` ke folder `Lib\x64` milik SDK.

```
cargo build --release                       lalin
cd lalin-slint && cargo build --release     lalin-slint
```

`lalin-slint` memerlukan font JetBrains Mono di `lalin-slint/ui/fonts/` (`JetBrainsMono-Regular.ttf` dan
`JetBrainsMono-Bold.ttf`). Pada GitHub Actions font diunduh otomatis. Hasil kompilasi lalin bernama
`netmon.exe` (nama proyek Cargo-nya), silakan ganti namanya.

## Lisensi dan kredit

Kode sumber di repositori ini dilisensikan di bawah [MIT License](LICENSE). Komponen pihak ketiga di bawah ini memiliki lisensinya sendiri.

- **Slint** (antarmuka lalin-slint) tersedia di bawah GPLv3, Royalty-free License, atau lisensi komersial,
  sesuai pilihan pengguna. Royalty-free License gratis untuk aplikasi desktop dengan syarat menampilkan
  atribusi Slint; lencananya ditampilkan di bagian atas README ini. Lihat <https://slint.dev/pricing> dan
  [FAQ lisensi Slint](https://github.com/slint-ui/slint/blob/master/FAQ.md#licensing).
- **JetBrains Mono** (font lalin-slint) berlisensi SIL Open Font License 1.1. Salinan lisensinya
  disertakan di artifact hasil kompilasi.
- **Npcap** memiliki lisensi sendiri; pengguna memasangnya secara terpisah. Lihat <https://npcap.com/>.
- Ikon aplikasi dibuat khusus untuk proyek ini.
- Pustaka Rust lain (`pcap`, `etherparse`, `crossterm`, `chrono`, `rfd`, `winresource`) memiliki lisensinya
  masing-masing.
