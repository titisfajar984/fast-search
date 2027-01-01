<p align="center">
  <img src="assets/social-preview.png" alt="Fast Search — Pencari File Windows Offline All-Rounder dengan Rust" width="100%" />
</p>

<h1 align="center">Fast Search</h1>

<p align="center">
  <strong>Aplikasi pencari file Windows offline <em>all-rounder</em> &amp; pratinjau instan yang dibangun dengan Rust.</strong><br/>
  Temukan, lihat pratinjau, putar media, dan rapikan <strong>semua jenis file di laptopmu</strong> (drive internal &amp; eksternal) dalam <strong>&lt; 1 ms</strong> — hanya memakai <strong>~33–63 MB RAM</strong>.
</p>

<p align="center">
  <a href="README.md">English</a> &nbsp;·&nbsp; <strong>Bahasa Indonesia</strong>
</p>

<p align="center">
  <a href="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml"><img src="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/titisfajar984/fast-search/releases/latest"><img src="https://img.shields.io/github/v/release/titisfajar984/fast-search?color=7AC733&label=rilis" alt="Rilis Terbaru" /></a>
  <img src="https://img.shields.io/badge/Rust-2021-orange?logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/RAM-33--63%20MB-7AC733" alt="Penggunaan RAM" />
  <img src="https://img.shields.io/badge/Offline-100%25%20Lokal-111827" alt="100% Offline" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/Lisensi-MIT-blue" alt="Lisensi MIT" /></a>
</p>

<p align="center">
  <a href="https://github.com/titisfajar984/fast-search/releases/latest"><strong>⬇ Unduh v1.0.3 (.exe, ~7 MB)</strong></a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-preview-pane-all-rounder">Preview Pane</a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-pembersih-penyimpanan--utilitas">Alat Pembersih</a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-mulai-cepat">Mulai Cepat</a>
</p>

---

## Kenapa Fast Search?

Windows Explorer sering macet (*Not Responding*) saat mencari file di drive berukuran besar — apalagi jika *Preview Pane* dinyalakan. **Fast Search** hadir sebagai alternatif desktop native berbasis Rust yang super ringan dan tetap mulus dipakai **dari laptop spek rendah (*kentang*) sampai workstation NVMe kelas atas**.

<p align="center">
  <img src="assets/task-manager-33mb.png" alt="Fast Search di Windows Task Manager — 0% CPU dan 33,3 MB RAM" width="660" />
</p>

<p align="center">
  <em>Penggunaan nyata di Task Manager: <strong>0% CPU &amp; 33,3 MB RAM</strong> saat standby (~45–63 MB saat aktif dipakai).</em>
</p>

---

## Perbandingan: Windows Explorer vs Fast Search

| Fitur | Windows Explorer | Fast Search `v1.0.3` |
|---|---|---|
| **Kecepatan Pencarian** | Lambat, sering *Not Responding* | **< 1 ms** pencarian paralel di RAM |
| **Preview Pane Samping** | Sering bikin macet saat klik file besar | **100% Asinkron All-Rounder** — putar Video/Audio langsung, PDF banyak halaman, dokumen Office, inspektor ZIP, gambar, kode &amp; folder |
| **HDD / SSD Eksternal Dicabut** | Tidak bisa dicari saat dicabut | **Offline Index** — isi drive eksternal tetap bisa dicari kapan saja dengan badge `OFFLINE` |
| **Penggunaan RAM** | 200–600+ MB | **~33–63 MB RAM** (Arena 20-byte kompak + pemangkasan memori OS otomatis) |
| **Pembersih Penyimpanan** | Cek manual folder per folder | **File Terbesar (1 Klik)**, **Cari Duplikat**, hapus aman ke **Recycle Bin**, **Rename (`F2`)**, &amp; **Export CSV/TXT** |
| **Hak Administrator** | N/A | **Tidak wajib** — langsung jalan klik ganda + pantau file baru *real-time* |
| **Privasi &amp; Internet** | Terhubung ke pencarian cloud/Bing OS | **100% Offline** — tanpa koneksi internet, tanpa telemetri |

---

## ✨ Preview Pane All-Rounder

Seluruh pratinjau berjalan asinkron di *worker thread* berprioritas rendah dengan pembatalan instan dan batas cache LRU 8 item, sehingga pindah-pindah file tidak pernah membuat layar lag:

| Jenis File | Format yang Didukung | Pengalaman Pratinjau |
|---|---|---|
| **Video** | `.mp4`, `.mov`, `.mkv`, `.avi`, `.wmv`, `.webm`, `.m4v` | **Pemutar video langsung** (Play/Pause, klik frame, slider durasi, info resolusi) memakai Windows Media Foundation bawaan — tanpa bloat FFmpeg |
| **Audio** | `.mp3`, `.wav`, `.m4a`, `.wma` | **Pemutar audio langsung** (Play/Pause, slider progres &amp; waktu putar) |
| **PDF** | `.pdf` | **Penampil multi-halaman** — buka **seluruh halaman PDF** dengan tombol `Prev / Next` atau scroll roda mouse via Windows `Windows.Data.Pdf` (tanpa Adobe Reader) |
| **Microsoft Office** | `.docx`, `.pptx`, `.xlsx` | Pratinjau teks langsung untuk **dokumen Word, slide PowerPoint, dan spreadsheet Excel** + tombol Salin Teks |
| **Arsip** | `.zip` | **Inspektor Isi ZIP** — lihat daftar file, folder, dan ukuran asli di dalam arsip tanpa mengekstrak |
| **Gambar** | `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.bmp`, `.ico` | Pratinjau tajam dengan penyesuaian ukuran otomatis &amp; info resolusi asli |
| **Kode, Teks &amp; Log** | `.rs`, `.js`, `.ts`, `.py`, `.json`, `.csv`, `.md`, `.txt`, `.log`, dll. | Tampilan monospace dengan **nomor baris**, batas aman 64 KB (file log bergiga-giga tetap terbuka instan), &amp; tombol Salin Teks |
| **Folder** | Semua folder | Jumlah item &amp; daftar isi folder yang bisa langsung dibuka dengan klik ganda |

---

## 🧹 Pembersih Penyimpanan & Utilitas

- **Pilihan Bahasa di Aplikasi (`ID` / `EN`)** — Ganti seluruh tampilan aplikasi secara langsung antara **Bahasa Indonesia** dan **English** lewat tombol 1-klik di bar atas atau di menu Pengaturan.
- **Dropdown Sub-Kategori & Kolom Jenis File Berwarna** — Buka dropdown di sidebar (*Dokumen → PDF, Word, Excel/CSV, PowerPoint, Visio*, serta Gambar, Video & Arsip) dan lihat atau urutkan hasil berdasarkan badge jenis file berwarna (`Excel · XLSX`, `Word · DOCX`, `PDF`, `PNG`, `JPG`, `Visio`, dll.).
- **File Terbesar (1 Klik)** — Langsung mengurutkan file dari ukuran terbesar di seluruh laptop atau per drive untuk cepat mengosongkan SSD/HDD yang penuh.
- **Cari Duplikat (2-Pass Hemat RAM)** — Mendeteksi file kembar (nama &amp; ukuran sama) dalam hitungan milidetik, lengkap dengan badge `2x` / `3x` dan estimasi total ruang yang bisa dihemat.
- **Hapus Aman ke Recycle Bin** — Dialog konfirmasi + Windows `SHFileOperationW` (tidak pernah menghapus permanen, selalu bisa dikembalikan dari Recycle Bin) dan langsung memperbarui hasil.
- **Ubah Nama Cepat (`F2`)** — Ganti nama file/folder langsung dengan validasi karakter aman Windows.
- **Export Hasil (`CSV` / `TXT`)** — Simpan hasil pencarian, daftar file terbesar, atau inventaris HDD eksternal ke `.csv` (UTF-8 BOM, langsung rapi di Excel) atau `.txt`.
- **Auto-Detect Drive Eksternal &amp; Offline Index** — Colok USB/HDD/SSD langsung terindeks otomatis; saat dicabut filenya tetap bisa dicari kapan saja.
- **Pantau File Baru Real-Time (Tanpa Admin)** — Memakai `ReadDirectoryChangesW` di folder profil pengguna (`Desktop`, `Documents`, `Downloads`, `Pictures`, `Videos`, `Music`) dengan 0% CPU saat idle.
- **Startup Instan (Smart Fresh-Cache)** — Melewati scan ulang SSD jika cache masih segar (< 6 jam), menjaga aplikasi cepat dibuka dan SSD tetap awet.

---

## 🏗 Arsitektur

<p align="center">
  <img src="assets/architecture-id.svg" alt="Diagram Arsitektur Fast Search — Drive Windows & Watcher Real-Time ke Arena Index Store 20-Byte, Mesin Pencari Rayon, UI Light Bento, dan Preview Pane Asinkron" width="100%" />
</p>

---

## 🚀 Mulai Cepat

### Opsi 1 — Unduh File `.exe` Langsung (Disarankan)
1. Unduh **`fast-search.exe`** (~7 MB, tanpa instalasi &amp; tanpa DLL tambahan) di halaman **[Releases](https://github.com/titisfajar984/fast-search/releases/latest)**.
2. *(Opsional)* Verifikasi keaslian file terhadap `SHA256SUMS.txt` dari GitHub Actions:
   ```powershell
   Get-FileHash .\fast-search.exe -Algorithm SHA256
   ```
3. Klik ganda **`fast-search.exe`** — langsung siap dipakai tanpa internet dan tanpa *Run as administrator*.

### Opsi 2 — Install lewat Scoop
```powershell
scoop install https://raw.githubusercontent.com/titisfajar984/fast-search/main/scoop/fast-search.json
```

### Opsi 3 — Build dari Source Code
Kebutuhan: Windows 10/11, [Rust](https://rustup.rs/) (stable MSVC), dan Visual Studio Build Tools.

```powershell
git clone https://github.com/titisfajar984/fast-search.git
cd fast-search
cargo test
cargo build --release
```

File hasil kompilasi tersedia di `target\release\fast-search.exe`.

---

## ⌨️ Shortcut Keyboard & Filter Pintar (Opsional)

<details>
<summary><strong>Klik untuk melihat daftar Shortcut Keyboard &amp; Filter Pencarian Lanjutan</strong></summary>

### Shortcut Keyboard

| Shortcut | Fungsi |
|---|---|
| `Alt + Space` | Tampilkan / sembunyikan Fast Search dari mana saja (*Global Hotkey*) |
| `Ctrl + F` / `Ctrl + L` | Fokus langsung ke kotak pencarian |
| `↑` / `↓` | Pindah hasil pencarian &amp; perbarui Preview Pane |
| `Enter` | Buka file yang dipilih |
| `Ctrl + Enter` | Buka folder lokasi file di Windows Explorer |
| `F2` | Ubah nama file atau folder |
| `Ctrl + Shift + C` | Salin alamat lengkap file (*Path*) ke clipboard |

### Filter Pintar Opsional

| Sintaks | Contoh | Kegunaan |
|---|---|---|
| Teks bebas / Fuzzy | `lap keu 2026` | Cocok persis, awalan, potongan nama, atau toleran typo/singkatan |
| Ekstensi | `ext:pdf,docx` atau `*.mp4` | Saring berdasarkan satu atau beberapa ekstensi |
| Drive | `drive:E:` | Cari khusus di drive tertentu (online maupun offline) |
| Ukuran | `size:>100mb`, `size:<500kb` | Saring berdasarkan ukuran (`b`, `kb`, `mb`, `gb`) |
| Tanggal Diubah | `dm:today`, `dm:7d`, `dm:30d` | File yang baru diubah (`today`, `7d`, `30d`, `12h`) |
| Kategori | `type:doc`, `type:vid`, `type:img` | Saring berdasarkan jenis (`dir`, `doc`, `img`, `vid`, `aud`, `arc`, `code`) |
| Pencarian Isi File | `content:"error 500"` | Cari teks di dalam file kode/txt/md/log (≤ 2 MB) |

</details>

---

## 🔒 Privasi, Keamanan & Windows SmartScreen

- **100% Offline** — Nol permintaan jaringan, nol pelacakan, nol sinkronisasi cloud.
- **Rilis Transparan** — Dibangun otomatis dari kode sumber terbuka lewat [GitHub Actions](.github/workflows/release.yml) dengan gerbang `cargo clippy -- -D warnings`, pengujian unit lengkap, dan `SHA256SUMS.txt`.
- **Bersih dari Pemicu Heuristik** — Menggunakan API resmi Windows (`ShellExecuteW` &amp; manifest `asInvoker`).
- **Tentang Windows SmartScreen** — Karena proyek open-source independen ini belum memiliki sertifikat *EV Code Signing* berbayar, Windows SmartScreen mungkin menampilkan *"Windows protected your PC"* saat pertama kali dijalankan. Klik **More info → Run anyway**, cocokkan hash dengan `SHA256SUMS.txt`, atau kompilasi sendiri langsung dari source code.

---

## 📄 Lisensi

Dirilis di bawah [Lisensi MIT](LICENSE). Kontribusi, laporan bug, dan ide fitur baru sangat diterima!
