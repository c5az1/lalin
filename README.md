# netmon

Pemantau lalu lintas jaringan ringan untuk terminal Windows, ditulis dengan Rust.
Menampilkan grafik kecepatan unduh dan unggah secara langsung, daftar koneksi
teraktif, serta rekap pemakaian harian dan bulanan, dengan filter paket ala
[Sniffnet](https://github.com/GyulyVGC/sniffnet).

Gaya grafiknya terinspirasi NetTraffic, dan warnanya terinspirasi
[blip](https://github.com/picogeeks/blip). Proyek ini bukan bagian dari ketiganya.

## Fitur

- **Grafik batang bertumpuk** 60 detik terakhir: merah = unggah, hijau = unduh,
  kuning = puncak total. Sumbu pindah otomatis antara kB/s dan MB/s.
- **Tabel 10 koneksi teratas** (protokol, alamat lokal, alamat remote, unduh, unggah).
- **Rekap "Hari ini" dan "Bulan ini"** dengan angka unduh, unggah, dan jumlah.
  Hari ini kembali ke nol pukul 00.00, bulan ini dihitung sejak tanggal 1
  (mengikuti jam komputer). Riwayat disimpan di `netmon_usage.csv`.
- **Filter paket (BPF)** yang ditanyakan saat program dibuka, termasuk penulisan
  singkat `IP:port`.
- **Hemat memori:** koneksi yang diam lebih dari 10 menit dihapus dari daftar
  (total harian dan bulanan tidak terpengaruh).
- Tampilan berwarna, tanpa berkedip, dan tidak menumpuk di riwayat gulir terminal.

## Kebutuhan

- Windows 10 atau 11
- [Npcap](https://npcap.com/) dengan opsi **WinPcap API-compatible Mode** tercentang
- Terminal dengan dukungan warna ANSI, misalnya Windows Terminal (disarankan
  membukanya sebagai Administrator)

## Mengunduh

Program dikompilasi otomatis oleh GitHub Actions.

1. Buka tab **Actions** di repositori ini, lalu pilih proses terbaru yang bercentang hijau.
2. Unduh **Artifacts** bernama `netmon-vX.Y.Z-windows` dan ekstrak.
3. Hasilnya berkas `netmon-vX.Y.Z.exe`.

## Cara memakai

```
netmon.exe                          pilih adapter otomatis, lalu tanya filter
netmon.exe -l                       tampilkan daftar adapter beserta nomornya
netmon.exe 3                        pakai adapter nomor 3
netmon.exe 3 "not 192.168.1.1:5555" pakai adapter 3 dan filter ini (tanpa tanya)
netmon.exe --version                tampilkan nomor versi
```

Tekan **Ctrl+C** untuk keluar.

### Filter

Saat dibuka, program menampilkan prompt `Filter>`:

| Ketik | Artinya |
|---|---|
| *(Enter)* | filter bawaan: `not (host 192.168.1.1 and port 5555)` |
| `semua` | tanpa filter |
| `help` | tampilkan bantuan dan contoh |
| `not 192.168.1.1:5555` | semua kecuali satu IP dan port |
| `not 192.168.1.1` | semua kecuali satu perangkat |
| `port 443` | hanya port 443 |
| `not 10.0.0.5:80 and not port 53` | gabungan beberapa pengecualian |

Filter memakai sintaks BPF (seperti tcpdump) dan bisa digabung dengan `and`, `or`,
`not`, serta tanda kurung. Penulisan singkat `IP:port` hanya untuk IPv4.
Untuk mengecualikan beberapa hal sekaligus, gabungkan dengan `and`, bukan `or`.

## Catatan penting

- Hanya lalu lintas **saat program berjalan** yang dihitung.
- Angka mengikuti adapter yang dipilih dan **hanya paket yang lolos filter**,
  termasuk lalu lintas ke perangkat lain di jaringan lokal. Angkanya bisa berbeda
  dari kuota penyedia internet.
- Satuan grafik adalah megabyte per detik (MB/s), bukan megabit (Mbps).
- Jalankan satu `netmon.exe` saja agar berkas riwayat tidak saling menimpa.
- Beberapa detik terakhir (sekitar 5 detik) bisa tidak tersimpan jika program ditutup.

## Berkas yang dibuat

| Berkas | Isi |
|---|---|
| `netmon_usage.csv` | riwayat harian (tanggal, unduh, unggah), di folder yang sama dengan `.exe` |

Hapus berkas ini untuk mengulang rekap dari nol.

## Menerbitkan versi baru

Nomor versi hanya diatur di satu tempat, yaitu `src/main.rs`:

```rust
const VERSION: &str = "0.3.0";
```

Ubah angkanya, lalu commit. GitHub Actions membaca nomor itu dan menamai hasil
kompilasi `netmon-vX.Y.Z.exe` di dalam artifact `netmon-vX.Y.Z-windows`.
Kode commit ikut tampil di judul program, misalnya `NETMON v0.3.0 (a1b2c3d)`.

## Kompilasi sendiri (opsional)

Butuh Rust, C++ Build Tools, dan [Npcap SDK](https://npcap.com/#download).
Arahkan variabel `LIB` ke folder `Lib\x64` milik SDK, lalu:

```
cargo build --release
```

Hasilnya ada di `target\release\netmon.exe`.
