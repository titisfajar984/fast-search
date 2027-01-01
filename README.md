<p align="center">
  <img src="assets/social-preview.png" alt="Fast Search — All-Rounder Offline Windows File Search in Rust" width="100%" />
</p>

<h1 align="center">Fast Search</h1>

<p align="center">
  <strong>All-rounder offline Windows file search &amp; instant preview built with Rust.</strong><br/>
  Find, preview, play, and clean up <strong>any file on your laptop</strong> across internal &amp; external drives in <strong>&lt; 1 ms</strong> — using only <strong>~33–63 MB RAM</strong>.
</p>

<p align="center">
  <strong>English</strong> &nbsp;·&nbsp; <a href="README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  <a href="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml"><img src="https://github.com/titisfajar984/fast-search/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/titisfajar984/fast-search/releases/latest"><img src="https://img.shields.io/github/v/release/titisfajar984/fast-search?color=7AC733&label=release" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Rust-2021-orange?logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/RAM-33--63%20MB-7AC733" alt="RAM Footprint" />
  <img src="https://img.shields.io/badge/Offline-100%25%20Local-111827" alt="100% Offline" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="https://github.com/titisfajar984/fast-search/releases/latest"><strong>⬇ Download v1.0.3 (.exe, ~7 MB)</strong></a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-all-rounder-preview-pane">Preview Pane</a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-storage-cleanup--utilities">Cleanup Tools</a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-quick-start">Quick Start</a>
</p>

---

## Why Fast Search?

Windows Explorer frequently freezes (*Not Responding*) when searching large drives — especially when the Preview Pane is turned on. **Fast Search** replaces that frustration with a native, memory-packed Rust desktop app engineered to feel effortless on **every laptop, from low-spec dual-core machines to high-end NVMe workstations**.

<p align="center">
  <img src="assets/task-manager-33mb.png" alt="Fast Search in Windows Task Manager — 0% CPU and 33.3 MB RAM" width="660" />
</p>

<p align="center">
  <em>Real-world Task Manager footprint: <strong>0% CPU &amp; 33.3 MB RAM</strong> idle (~45–63 MB while actively browsing).</em>
</p>

---

## Windows Explorer vs Fast Search

| Capability | Windows Explorer | Fast Search `v1.0.3` |
|---|---|---|
| **Search Speed** | Slow; frequently hangs (*Not Responding*) | **< 1 ms** parallel in-RAM search |
| **Side Preview Pane** | Freezes UI on large PDFs, videos, or logs | **100% Async All-Rounder** — live Video/Audio playback, multi-page PDF, Office docs, ZIP inspector, images, code &amp; folders |
| **Unplugged External HDD / SSD** | Unsearchable once unplugged | **Offline Index** — search unplugged drives anytime with an `OFFLINE` badge |
| **Memory Usage** | 200–600+ MB | **~33–63 MB RAM** (20-byte packed Arena + OS working-set trim) |
| **Storage Cleanup** | Manual folder-by-folder hunting | **1-Click Largest Files**, **Duplicate Finder**, safe **Recycle Bin** delete, **F2 Rename**, &amp; **Export CSV/TXT** |
| **Administrator Rights** | N/A | **Not required** — works out of the box with real-time user-folder watching |
| **Privacy &amp; Network** | Integrated with OS cloud/Bing search | **100% Offline** — zero network calls, zero telemetry |

---

## ✨ All-Rounder Preview Pane

All previews run asynchronously on dedicated low-priority worker threads with instant cancellation and a strict 8-item LRU cache so scrolling through results never stutters:

| File Category | Supported Formats | Preview Experience |
|---|---|---|
| **Video** | `.mp4`, `.mov`, `.mkv`, `.avi`, `.wmv`, `.webm`, `.m4v` | **Built-in live video player** (Play/Pause, click frame, timeline scrubbing, duration &amp; resolution) via native Windows Media Foundation — zero FFmpeg bloat |
| **Audio** | `.mp3`, `.wav`, `.m4a`, `.wma` | **Built-in audio player** (Play/Pause, interactive seek bar &amp; live duration) |
| **PDF** | `.pdf` | **Multi-page viewer** — flip through **every page** via `Prev / Next` buttons or mouse scroll wheel using native Windows `Windows.Data.Pdf` (no Adobe Reader needed) |
| **Microsoft Office** | `.docx`, `.pptx`, `.xlsx` | Instant readable **document, slide, and spreadsheet text preview** + 1-click Copy Text |
| **Archives** | `.zip` | **Live ZIP Inspector** — browse files, folders, and uncompressed sizes inside archives without extracting |
| **Images** | `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.bmp`, `.ico` | Crisp aspect-preserving preview with original resolution metadata |
| **Code, Text &amp; Logs** | `.rs`, `.js`, `.ts`, `.py`, `.json`, `.csv`, `.md`, `.txt`, `.log`, etc. | Monospace viewer with **line numbers**, safe 64 KB cap (multi-GB logs open instantly), &amp; 1-click Copy Text |
| **Folders** | Any directory | Item count &amp; clickable directory listing (double-click to open items directly) |

---

## 🧹 Storage Cleanup & Utilities

- **Bilingual App UI (`ID` / `EN`)** — Switch the entire desktop interface live between **Bahasa Indonesia** and **English** with 1 click from the top bar or Settings.
- **Collapsible Sub-Category Filters & Sortable Type Badges** — Expand sidebar categories (*Document → PDF, Word, Excel/CSV, PowerPoint, Visio*, plus Images, Videos & Archives) and sort results by color-coded file type (`Excel · XLSX`, `Word · DOCX`, `PDF`, `PNG`, `JPG`, `Visio`, etc.).
- **Largest Files (1 Click)** — Instantly rank the biggest files across your entire laptop or any single drive to reclaim SSD/HDD space fast.
- **Duplicate Finder (2-Pass Low-RAM)** — Detects duplicate files (identical name &amp; size) in milliseconds, marks them with `2x` / `3x` badges, and shows total reclaimable storage.
- **Safe Move to Recycle Bin** — Delete clutter safely with a confirmation dialog using Windows `SHFileOperationW` (always recoverable from the Recycle Bin) and instant live index updates.
- **Quick Rename (`F2`)** — Rename files/folders inline with Windows filename validation.
- **Export Results (`CSV` / `TXT`)** — Export any search, largest-file list, or external drive inventory straight to Excel-ready UTF-8 BOM `.csv` or clean `.txt`.
- **Auto-Detect External Drives &amp; Offline Index** — Plug in any USB/HDD/SSD for automatic indexing; unplug it and keep searching its contents anytime.
- **Real-Time Non-Admin Watcher** — Uses `ReadDirectoryChangesW` on your User Profile (`Desktop`, `Documents`, `Downloads`, `Pictures`, `Videos`, `Music`) at 0% idle CPU so newly saved or downloaded files appear immediately.
- **Smart Fresh-Cache Startup** — Skips redundant full-SSD scans when your local cache is fresh (< 6 hours), keeping startups instant and disk wear minimal.

---

## 🏗 Architecture

<p align="center">
  <img src="assets/architecture.svg" alt="Fast Search System Architecture — Windows Drives & Real-Time Watcher into 20-Byte Arena Index Store, Rayon Query Engine, Light Bento UI, and Async Preview Pane" width="100%" />
</p>

---

## 🚀 Quick Start

### Option 1 — Standalone Executable (Recommended)
1. Download **`fast-search.exe`** (~7 MB, zero external DLLs) from **[Releases](https://github.com/titisfajar984/fast-search/releases/latest)**.
2. *(Optional)* Verify integrity against `SHA256SUMS.txt` generated by GitHub Actions:
   ```powershell
   Get-FileHash .\fast-search.exe -Algorithm SHA256
   ```
3. Double-click **`fast-search.exe`** — no installer, no internet, and no Administrator rights required.

### Option 2 — Install via Scoop
```powershell
scoop install https://raw.githubusercontent.com/titisfajar984/fast-search/main/scoop/fast-search.json
```

### Option 3 — Build from Source
Requirements: Windows 10/11, [Rust](https://rustup.rs/) (stable MSVC), and Visual Studio Build Tools.

```powershell
git clone https://github.com/titisfajar984/fast-search.git
cd fast-search
cargo test
cargo build --release
```

Output binary: `target\release\fast-search.exe`.

---

## ⌨️ Keyboard Shortcuts & Optional Smart Filters

<details>
<summary><strong>Click to expand Keyboard Shortcuts &amp; Advanced Filter Syntax</strong></summary>

### Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Alt + Space` | Toggle Fast Search window from anywhere (Global Hotkey) |
| `Ctrl + F` / `Ctrl + L` | Focus search bar |
| `↑` / `↓` | Navigate results &amp; live-update Preview Pane |
| `Enter` | Open selected file |
| `Ctrl + Enter` | Reveal file in Windows Explorer |
| `F2` | Rename selected file or folder |
| `Ctrl + Shift + C` | Copy full path to clipboard |

### Optional Smart Search Filters

| Syntax | Example | Description |
|---|---|---|
| Free text / Fuzzy | `lap keu 2026` | Matches exact, prefix, substring, or typo-tolerant fuzzy subsequence |
| Extension | `ext:pdf,docx` or `*.mp4` | Filter by one or more extensions |
| Drive | `drive:E:` | Limit results to a specific drive (online or offline) |
| Size | `size:>100mb`, `size:<500kb` | Filter by size (`b`, `kb`, `mb`, `gb`) |
| Date Modified | `dm:today`, `dm:7d`, `dm:30d` | Filter recently modified files (`today`, `7d`, `30d`, `12h`) |
| Category | `type:doc`, `type:vid`, `type:img` | Filter by type (`dir`, `doc`, `img`, `vid`, `aud`, `arc`, `code`) |
| Content Search | `content:"error 500"` | On-demand text search inside code/txt/md/log files (≤ 2 MB) |

</details>

---

## 🔒 Privacy, Security & SmartScreen

- **100% Offline** — Zero network requests, zero analytics, zero cloud indexing.
- **Transparent Releases** — Built automatically from public source via [GitHub Actions](.github/workflows/release.yml) with `cargo clippy -- -D warnings`, full test suite, and `SHA256SUMS.txt`.
- **Zero Heuristic Triggers** — Uses official Windows Shell (`ShellExecuteW`) and standard user-level APIs (`asInvoker` manifest).
- **About Windows SmartScreen** — As an independent open-source project without a paid EV Code Signing certificate yet, Windows SmartScreen may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway**, verify `SHA256SUMS.txt`, or build directly from source.

---

## 📄 License

Released under the [MIT License](LICENSE). Contributions, bug reports, and feature ideas are always welcome!
