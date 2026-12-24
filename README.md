<p align="center">
  <img src="assets/logo.png" alt="fast-search logo" width="120" />
</p>

<h1 align="center">fast-search</h1>

<p align="center">
  <strong>Blazing-fast, ultra-lightweight offline Windows file search built with Rust.</strong><br/>
  No more Windows Explorer <em>"Not Responding"</em> — instant sub-second search across internal &amp; external drives, Offline Index for unplugged HDDs/SSDs, and an async Side Preview Pane in ~35–66 MB RAM.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2021-orange?logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/RAM-~35--66%20MB-7AC733" alt="RAM" />
  <img src="https://img.shields.io/badge/Offline-100%25%20Local-111827" alt="Offline" />
  <img src="https://img.shields.io/badge/License-MIT-blue" alt="MIT License" />
</p>

---

## Why `fast-search`?

Windows Explorer often freezes (*Not Responding*) when searching large drives, especially with the Preview Pane enabled. **`fast-search`** solves this with a pure-Rust, memory-packed arena engine designed to stay butter-smooth from low-spec laptops to high-end workstations:

- **Ultra-Low Memory (~35–66 MB RAM)** — Uses a 20-byte packed `ArenaEntry` and contiguous string arenas (only 4 allocations per drive instead of millions of heap allocations) plus automatic OS working-set trimming.
- **Works Out of the Box (No Admin Required)** — Native Windows `FindFirstFileExW` (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`) streams results live within `< 1 second`, and persists a versioned local cache so subsequent startups are instant. *(Optional: Run as Administrator to unlock NTFS MFT turbo scanning.)*
- **Auto-Detect External Drives + Offline Index** — Plug in any USB/HDD/SSD and it is indexed automatically in the background. Unplug it, and its files remain searchable with an **`OFFLINE`** badge so you always know which drive holds a file.
- **Anti-Freeze Side Preview Pane** — Runs on a dedicated low-priority worker thread with instant cancellation and a bounded LRU cache:
  - **PDF Page 1** via native Windows 10/11 `Windows.Data.Pdf` (no Adobe Reader needed)
  - **Images** (`png, jpg, webp, gif, bmp, ico`) with aspect-preserving auto-resize
  - **Code / Text / Logs** (safe 64 KB cap so multi-GB logs open instantaneously)
  - **Video & Office Thumbnails** via Windows Shell (`IShellItemImageFactory`)
  - **Folder Contents** & full file metadata
- **All-Rounder Productivity** — Fuzzy search (`lapkeu` → `Laporan_Keuangan_2026.xlsx`), on-demand content search (`content:"error 500"`), Pin/Favorites, Recent Searches, Exclude/Ignore Folders, Global Hotkey (`Alt + Space`), System Tray standby, and Single-Instance guard.

---

## Architecture

```mermaid
flowchart LR
    A["Windows Drives (C:, D:, USB/HDD)"] --> B["Background Indexer (Low-Priority)"]
    B --> C["20-Byte ArenaEntry + Contiguous String Arena"]
    C <--> D["Versioned Local Cache (%LOCALAPPDATA%)"]
    C --> E["Parallel Search Engine (Rayon, 8-Byte MatchRef)"]
    E --> F["Clean Light Bento UI (egui 60fps Virtualized List)"]
    F --> G["Async Preview Worker (Cancel Token + Windows.Data.Pdf + Shell Thumb)"]
```

---

## Search Syntax & Filters

| Syntax | Example | Description |
|---|---|---|
| Free text / Fuzzy | `lap keu 2026` | Matches exact, prefix, substring, or fuzzy subsequence |
| Extension | `ext:pdf,docx` or `*.mp4` | Filter by one or more file extensions |
| Drive | `drive:E:` | Search only inside a specific drive (online or offline) |
| Size | `size:>100mb`, `size:<500kb` | Filter files by size (`b`, `kb`, `mb`, `gb`) |
| Date Modified | `dm:today`, `dm:7d`, `dm:30d` | Filter recently modified files (`today`, `7d`, `30d`, `12h`) |
| Category | `type:doc`, `type:img`, `type:vid` | Filter by category (`dir`, `doc`, `img`, `vid`, `aud`, `arc`, `code`) |
| Content Search | `content:"error 500"` | On-demand text search inside code/txt/md/log files (≤ 2 MB) |

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Alt + Space` | Toggle `fast-search` window from anywhere (Global Hotkey) |
| `Ctrl + L` / `Ctrl + F` | Focus search bar |
| `↑` / `↓` | Navigate search results & live-update Preview Pane |
| `Enter` | Open selected file |
| `Ctrl + Enter` | Reveal file in Windows Explorer |
| `Ctrl + Shift + C` | Copy full path to clipboard |

---

## Quick Start

### Option 1: Download Standalone Executable
1. Download `fast-search.exe` (~7 MB, zero dependencies) from the **[Releases](../../releases)** page.
2. Double-click `fast-search.exe` — no installation, no internet, and no Administrator rights required.

### Option 2: Build from Source
Requirements: Windows 10/11, [Rust](https://rustup.rs/) (stable MSVC), and Visual Studio Build Tools.

```powershell
git clone https://github.com/titisfajar984/fast-search.git
cd fast-search
cargo test
cargo build --release
```

The standalone binary will be created at `target\release\fast-search.exe`.

---

## Privacy & Safety

- **100% Offline** — Zero network requests, zero telemetry, zero background cloud sync.
- **Local Data Only** — Index caches and settings are stored strictly under `%LOCALAPPDATA%\fast-search`.
- **Safe Against Corrupt/Old Caches** — Every cache file carries an 8-byte magic + schema version header and hard deserialization size limits.

---

## License

MIT License — see [LICENSE](LICENSE) for details.
