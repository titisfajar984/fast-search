<p align="center">
  <img src="assets/social-preview.png" alt="fast-search — Instant Offline Windows File Search in Rust" width="100%" />
</p>

<h1 align="center">fast-search</h1>

<p align="center">
  <strong>All-rounder offline Windows file search built with Rust.</strong><br/>
  No more Windows Explorer <em>"Not Responding"</em> — find and preview <strong>any file on your laptop</strong> (documents, photos, videos, audio, archives, code, folders) across internal &amp; external drives in <strong>&lt; 1 ms</strong> and <strong>~33 MB RAM</strong>.
</p>

<p align="center">
  <a href="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml"><img src="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/titisfajar984/fast-search/releases/latest"><img src="https://img.shields.io/github/v/release/titisfajar984/fast-search?color=7AC733" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Rust-2021-orange?logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/RAM-~33%20MB%20Idle-7AC733" alt="RAM" />
  <img src="https://img.shields.io/badge/Offline-100%25%20Local-111827" alt="Offline" />
  <img src="https://img.shields.io/badge/License-MIT-blue" alt="MIT License" />
</p>

---

## Real-World Footprint (Task Manager)

<p align="center">
  <img src="assets/task-manager-33mb.png" alt="Fast Search Task Manager — 0% CPU and 33.3 MB RAM" width="680" />
</p>

<p align="center">
  <em>0% CPU &amp; 33.3 MB RAM on Windows 11 with full local index ready — runs smoothly from low-spec laptops to high-end workstations.</em>
</p>

---

## Windows Explorer vs `fast-search`

| Feature | Windows Explorer | `fast-search` |
|---|---|---|
| **Search Speed** | Slow, frequently *Not Responding* on large drives | **< 1 ms** parallel search in RAM |
| **Side Preview Pane** | Often freezes UI on large files | **100% Async All-Rounder** — **live Video player**, **Audio player**, **multi-page PDF viewer** (Prev/Next + scroll), **Word/Excel/PowerPoint text preview**, **ZIP inspector**, **images**, **code with line numbers**, &amp; **folder contents** |
| **Storage Cleanup** | Manual sorting per folder | **1-Click Largest Files**, **Duplicate Finder** (with recoverable Recycle Bin delete), **F2 Rename**, &amp; **Export CSV/TXT** |
| **Unplugged External HDD/SSD** | Cannot search once unplugged | **Offline Index** — search unplugged drives anytime with `OFFLINE` badge |
| **Memory Footprint** | 200–600+ MB | **~33 MB idle / ~66 MB active** (20-byte packed Arena) |
| **Admin Rights** | N/A | **Not required** (optional Admin unlocks NTFS MFT turbo) |
| **Fuzzy & Content Search** | Basic substring only | **Fuzzy search** (`lapkeu` → `Laporan_Keuangan`) + `content:"text"` |
| **Privacy & Telemetry** | Tied to OS cloud/Bing indexing | **100% Offline**, zero network requests, zero telemetry |

---

## Key Features

- **20-Byte Packed Arena Engine** — All filenames & folder paths live in contiguous byte arenas (only 4 allocations per drive) with automatic OS working-set trimming.
- **Zero-Admin Instant Start** — Native Windows `FindFirstFileExW` (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`) streams results live in `< 1 second` and saves a schema-versioned local cache for instant startups.
- **Auto-Detect External Drives + Offline Index** — Plug in any USB/HDD/SSD to index automatically; unplug it and keep searching its contents with an **`OFFLINE`** indicator.
- **Anti-Freeze Side Preview Pane (All File Types)** — Dedicated low-priority worker thread with strict 8-item LRU cache (keeps RAM within 40–70 MB):
  - **Live Video Player** (`mp4, mov, mkv, avi, wmv, webm`) — Play/Pause &amp; timeline scrubbing via native Windows Media Foundation (zero FFmpeg bloat)
  - **Live Audio Player** (`mp3, wav, m4a, wma`) — Play/Pause &amp; seek bar right inside the preview pane
  - **Multi-Page PDF Viewer** — Navigate **all pages** with `Prev / Next` buttons or mouse scroll wheel via native Windows `Windows.Data.Pdf`
  - **Office Document Preview** (`docx, pptx, xlsx`) — Instant readable document, slide, and spreadsheet preview
  - **ZIP Archive Inspector** — View files, folders, and sizes inside `.zip` archives without extracting
  - **Images, Code &amp; Logs** — Auto-resized images + monospace code/log viewer with line numbers &amp; 1-click Copy Text
- **Storage Cleanup &amp; Utilities (v1.0.0)** — **1-Click Largest Files**, **Duplicate Finder** (with estimated reclaimable space &amp; safe **Move to Recycle Bin**), **F2 Rename**, **Export to CSV (Excel) / TXT**, and real-time non-Admin background file watcher (`ReadDirectoryChangesW`).
- **Keyboard-First Productivity** — Global Hotkey (`Alt + Space`), System Tray standby, Single-Instance guard, Pin/Favorites, Recent Searches, and Exclude/Ignore Folders.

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

### Option 1: Download Standalone Executable (Recommended)
1. Download `fast-search.exe` (~7 MB, zero dependencies) from **[Releases](https://github.com/titisfajar984/fast-search/releases/latest)**.
2. *(Optional)* Verify integrity against the GitHub Actions-generated `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\fast-search.exe -Algorithm SHA256
   ```
3. Double-click `fast-search.exe` — no installation, no internet, and no Administrator rights required.

### Option 2: Install via Scoop
```powershell
scoop install https://raw.githubusercontent.com/titisfajar984/fast-search/main/scoop/fast-search.json
```

### Option 3: Build from Source
Requirements: Windows 10/11, [Rust](https://rustup.rs/) (stable MSVC), and Visual Studio Build Tools.

```powershell
git clone https://github.com/titisfajar984/fast-search.git
cd fast-search
cargo test
cargo build --release
```

The standalone binary is created at `target\release\fast-search.exe`.

---

## Privacy & Security

- **100% Offline** — Zero network requests, zero telemetry, zero background cloud sync.
- **Transparent Releases** — Automated builds via [GitHub Actions](.github/workflows/release.yml) with `cargo clippy -- -D warnings`, full unit tests, and `SHA256SUMS.txt`.
- **Safe Local Cache** — Stored strictly under `%LOCALAPPDATA%\fast-search` with an 8-byte magic + schema version header and hard deserialization size caps.
- **About Windows SmartScreen** — Because `fast-search` is an independent open-source project without a paid EV Code Signing certificate yet, Windows SmartScreen may show *"Windows protected your PC"* on first run. Click **More info → Run anyway**, verify the file against `SHA256SUMS.txt` built by GitHub Actions, or build directly from source with `cargo build --release`.

---

## License

MIT License — see [LICENSE](LICENSE) for details.
