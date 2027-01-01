use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Supported application UI languages (persisted in `config.json`, instant live switching).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Id,
    En,
}

impl Language {
    #[inline]
    pub const fn t<'a>(self, id: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Id => id,
            Self::En => en,
        }
    }

    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Id => "ID",
            Self::En => "EN",
        }
    }

    #[inline]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Id => "Bahasa Indonesia",
            Self::En => "English",
        }
    }

    #[inline]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Id => Self::En,
            Self::En => Self::Id,
        }
    }
}

/// High-level semantic category for quick filter chips & vector icons.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileCategory {
    All = 0,
    Folder = 1,
    Document = 2,
    Image = 3,
    Video = 4,
    Audio = 5,
    Archive = 6,
    Code = 7,
    Other = 8,
}

impl FileCategory {
    #[inline]
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Folder,
            2 => Self::Document,
            3 => Self::Image,
            4 => Self::Video,
            5 => Self::Audio,
            6 => Self::Archive,
            7 => Self::Code,
            8 => Self::Other,
            _ => Self::All,
        }
    }

    pub fn from_ext(ext: &str, is_dir: bool) -> Self {
        if is_dir {
            return Self::Folder;
        }
        if ext.eq_ignore_ascii_case("pdf")
            || ext.eq_ignore_ascii_case("doc")
            || ext.eq_ignore_ascii_case("docx")
            || ext.eq_ignore_ascii_case("xls")
            || ext.eq_ignore_ascii_case("xlsx")
            || ext.eq_ignore_ascii_case("xlsm")
            || ext.eq_ignore_ascii_case("ppt")
            || ext.eq_ignore_ascii_case("pptx")
            || ext.eq_ignore_ascii_case("vsd")
            || ext.eq_ignore_ascii_case("vsdx")
            || ext.eq_ignore_ascii_case("vss")
            || ext.eq_ignore_ascii_case("vssx")
            || ext.eq_ignore_ascii_case("vst")
            || ext.eq_ignore_ascii_case("vstx")
            || ext.eq_ignore_ascii_case("txt")
            || ext.eq_ignore_ascii_case("rtf")
            || ext.eq_ignore_ascii_case("odt")
            || ext.eq_ignore_ascii_case("ods")
            || ext.eq_ignore_ascii_case("odp")
            || ext.eq_ignore_ascii_case("csv")
            || ext.eq_ignore_ascii_case("epub")
            || ext.eq_ignore_ascii_case("md")
        {
            return Self::Document;
        }
        if ext.eq_ignore_ascii_case("png")
            || ext.eq_ignore_ascii_case("jpg")
            || ext.eq_ignore_ascii_case("jpeg")
            || ext.eq_ignore_ascii_case("webp")
            || ext.eq_ignore_ascii_case("gif")
            || ext.eq_ignore_ascii_case("bmp")
            || ext.eq_ignore_ascii_case("svg")
            || ext.eq_ignore_ascii_case("ico")
            || ext.eq_ignore_ascii_case("tif")
            || ext.eq_ignore_ascii_case("tiff")
            || ext.eq_ignore_ascii_case("heic")
            || ext.eq_ignore_ascii_case("raw")
            || ext.eq_ignore_ascii_case("psd")
            || ext.eq_ignore_ascii_case("ai")
        {
            return Self::Image;
        }
        if ext.eq_ignore_ascii_case("mp4")
            || ext.eq_ignore_ascii_case("mkv")
            || ext.eq_ignore_ascii_case("avi")
            || ext.eq_ignore_ascii_case("mov")
            || ext.eq_ignore_ascii_case("wmv")
            || ext.eq_ignore_ascii_case("flv")
            || ext.eq_ignore_ascii_case("webm")
            || ext.eq_ignore_ascii_case("m4v")
            || ext.eq_ignore_ascii_case("mpg")
            || ext.eq_ignore_ascii_case("mpeg")
            || ext.eq_ignore_ascii_case("3gp")
        {
            return Self::Video;
        }
        if ext.eq_ignore_ascii_case("mp3")
            || ext.eq_ignore_ascii_case("wav")
            || ext.eq_ignore_ascii_case("flac")
            || ext.eq_ignore_ascii_case("aac")
            || ext.eq_ignore_ascii_case("ogg")
            || ext.eq_ignore_ascii_case("m4a")
            || ext.eq_ignore_ascii_case("wma")
            || ext.eq_ignore_ascii_case("opus")
        {
            return Self::Audio;
        }
        if ext.eq_ignore_ascii_case("zip")
            || ext.eq_ignore_ascii_case("rar")
            || ext.eq_ignore_ascii_case("7z")
            || ext.eq_ignore_ascii_case("tar")
            || ext.eq_ignore_ascii_case("gz")
            || ext.eq_ignore_ascii_case("bz2")
            || ext.eq_ignore_ascii_case("xz")
            || ext.eq_ignore_ascii_case("iso")
            || ext.eq_ignore_ascii_case("cab")
        {
            return Self::Archive;
        }
        if ext.eq_ignore_ascii_case("rs")
            || ext.eq_ignore_ascii_case("js")
            || ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("tsx")
            || ext.eq_ignore_ascii_case("jsx")
            || ext.eq_ignore_ascii_case("py")
            || ext.eq_ignore_ascii_case("c")
            || ext.eq_ignore_ascii_case("cpp")
            || ext.eq_ignore_ascii_case("h")
            || ext.eq_ignore_ascii_case("hpp")
            || ext.eq_ignore_ascii_case("cs")
            || ext.eq_ignore_ascii_case("java")
            || ext.eq_ignore_ascii_case("go")
            || ext.eq_ignore_ascii_case("rb")
            || ext.eq_ignore_ascii_case("php")
            || ext.eq_ignore_ascii_case("html")
            || ext.eq_ignore_ascii_case("css")
            || ext.eq_ignore_ascii_case("scss")
            || ext.eq_ignore_ascii_case("json")
            || ext.eq_ignore_ascii_case("toml")
            || ext.eq_ignore_ascii_case("yaml")
            || ext.eq_ignore_ascii_case("yml")
            || ext.eq_ignore_ascii_case("xml")
            || ext.eq_ignore_ascii_case("sql")
            || ext.eq_ignore_ascii_case("sh")
            || ext.eq_ignore_ascii_case("ps1")
            || ext.eq_ignore_ascii_case("bat")
            || ext.eq_ignore_ascii_case("cmd")
            || ext.eq_ignore_ascii_case("ini")
            || ext.eq_ignore_ascii_case("cfg")
            || ext.eq_ignore_ascii_case("log")
            || ext.eq_ignore_ascii_case("env")
        {
            return Self::Code;
        }
        Self::Other
    }

    pub fn label_in(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::All, Language::Id) => "Semua",
            (Self::All, Language::En) => "All",
            (Self::Folder, Language::Id) => "Folder",
            (Self::Folder, Language::En) => "Folders",
            (Self::Document, Language::Id) => "Dokumen",
            (Self::Document, Language::En) => "Documents",
            (Self::Image, Language::Id) => "Gambar",
            (Self::Image, Language::En) => "Images",
            (Self::Video, Language::Id) => "Video",
            (Self::Video, Language::En) => "Videos",
            (Self::Audio, _) => "Audio",
            (Self::Archive, Language::Id) => "Arsip",
            (Self::Archive, Language::En) => "Archives",
            (Self::Code, Language::Id) => "Kode",
            (Self::Code, Language::En) => "Code",
            (Self::Other, Language::Id) => "Lainnya",
            (Self::Other, Language::En) => "Other",
        }
    }

    /// Sub-category extension presets shown in collapsible sidebar dropdowns.
    pub fn subfilters_in(self, lang: Language) -> &'static [(&'static str, &'static [&'static str])] {
        match (self, lang) {
            (Self::Document, Language::Id) => &[
                ("PDF", &["pdf"]),
                ("Word", &["doc", "docx", "rtf", "odt"]),
                ("Excel / CSV", &["xls", "xlsx", "xlsm", "csv", "ods"]),
                ("PowerPoint", &["ppt", "pptx", "odp"]),
                ("Visio", &["vsd", "vsdx", "vss", "vssx", "vst", "vstx"]),
                ("Teks / Catatan", &["txt", "md", "epub"]),
            ],
            (Self::Document, Language::En) => &[
                ("PDF", &["pdf"]),
                ("Word", &["doc", "docx", "rtf", "odt"]),
                ("Excel / CSV", &["xls", "xlsx", "xlsm", "csv", "ods"]),
                ("PowerPoint", &["ppt", "pptx", "odp"]),
                ("Visio", &["vsd", "vsdx", "vss", "vssx", "vst", "vstx"]),
                ("Text / Notes", &["txt", "md", "epub"]),
            ],
            (Self::Image, Language::Id) => &[
                ("PNG / JPG / WebP", &["png", "jpg", "jpeg", "webp"]),
                ("Desain (PSD / AI / SVG)", &["psd", "ai", "svg"]),
                (
                    "GIF / RAW / Lainnya",
                    &["gif", "bmp", "ico", "tif", "tiff", "heic", "raw"],
                ),
            ],
            (Self::Image, Language::En) => &[
                ("PNG / JPG / WebP", &["png", "jpg", "jpeg", "webp"]),
                ("Design (PSD / AI / SVG)", &["psd", "ai", "svg"]),
                (
                    "GIF / RAW / Other",
                    &["gif", "bmp", "ico", "tif", "tiff", "heic", "raw"],
                ),
            ],
            (Self::Video, _) => &[
                ("MP4 / MOV", &["mp4", "mov", "m4v"]),
                ("MKV / AVI / WebM", &["mkv", "avi", "webm", "wmv", "flv"]),
            ],
            (Self::Archive, _) => &[
                ("ZIP", &["zip"]),
                ("RAR / 7Z", &["rar", "7z"]),
                ("ISO / TAR / GZ", &["iso", "tar", "gz", "bz2", "xz"]),
            ],
            _ => &[],
        }
    }
}

/// Compact 32-bit encoded file size:
/// - Top 2 bits = unit (`0` = bytes up to 1 GB, `1` = KB up to 1 TB, `2` = MB up to 1 PB)
#[inline]
pub fn pack_size(bytes: u64) -> u32 {
    const LIMIT: u64 = (1 << 30) - 1;
    if bytes <= LIMIT {
        bytes as u32
    } else if (bytes >> 10) <= LIMIT {
        (1u32 << 30) | ((bytes >> 10) as u32)
    } else {
        (2u32 << 30) | (((bytes >> 20).min(LIMIT)) as u32)
    }
}

#[inline]
pub fn unpack_size(packed: u32) -> u64 {
    let unit = packed >> 30;
    let val = (packed & ((1u32 << 30) - 1)) as u64;
    match unit {
        0 => val,
        1 => val << 10,
        _ => val << 20,
    }
}

/// Ultra-compact 20-byte Copy struct (ZERO per-file heap allocations!).
/// 1,000,000 files = ONLY 20 MB for the entire entry array!
#[repr(C)]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ArenaEntry {
    pub name_off: u32,
    pub name_len: u16,
    pub flags: u16, // bits 0..4 = category, bit 4 = is_dir
    pub dir_id: u32,
    pub size_packed: u32,
    pub modified_secs: u32,
}

impl ArenaEntry {
    #[inline]
    pub fn category(&self) -> FileCategory {
        FileCategory::from_u8((self.flags & 0x0F) as u8)
    }

    #[inline]
    pub fn is_dir(&self) -> bool {
        (self.flags & 0x10) != 0
    }

    #[inline]
    pub fn size_bytes(&self) -> u64 {
        unpack_size(self.size_packed)
    }
}

/// Span pointing into `dir_arena`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DirSpan {
    pub off: u32,
    pub len: u16,
}

/// Contiguous Arena-backed volume index:
/// Only 4 Vec allocations total per drive (regardless of whether there are 10k or 2M files!).
/// Keeps Task Manager RAM around 50-100 MB even on huge drives.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolumeData {
    pub dir_arena: Vec<u8>,
    pub dir_spans: Vec<DirSpan>,
    pub name_arena: Vec<u8>,
    pub entries: Vec<ArenaEntry>,
}

impl VolumeData {
    pub fn push_dir(&mut self, dir: &str) -> u32 {
        let bytes = dir.as_bytes();
        let off = self.dir_arena.len() as u32;
        let len = bytes.len().min(u16::MAX as usize) as u16;
        self.dir_arena.extend_from_slice(&bytes[..len as usize]);
        let id = self.dir_spans.len() as u32;
        self.dir_spans.push(DirSpan { off, len });
        id
    }

    pub fn push_entry(
        &mut self,
        name: &str,
        dir_id: u32,
        size: u64,
        modified_secs: i64,
        is_dir: bool,
    ) {
        let bytes = name.as_bytes();
        let name_off = self.name_arena.len() as u32;
        let name_len = bytes.len().min(u16::MAX as usize) as u16;
        self.name_arena.extend_from_slice(&bytes[..name_len as usize]);

        let ext = if is_dir {
            ""
        } else {
            name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
        };
        let cat = FileCategory::from_ext(ext, is_dir) as u16;
        let flags = (cat & 0x0F) | if is_dir { 0x10 } else { 0 };
        let mod_u32 = modified_secs.clamp(0, u32::MAX as i64) as u32;

        self.entries.push(ArenaEntry {
            name_off,
            name_len,
            flags,
            dir_id,
            size_packed: pack_size(size),
            modified_secs: mod_u32,
        });
    }

    #[inline]
    pub fn entry_name(&self, e: &ArenaEntry) -> &str {
        let start = e.name_off as usize;
        let end = start + e.name_len as usize;
        self.name_arena
            .get(start..end)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
    }

    #[inline]
    pub fn entry_ext<'a>(&'a self, e: &ArenaEntry) -> &'a str {
        if e.is_dir() {
            ""
        } else {
            self.entry_name(e)
                .rsplit_once('.')
                .map(|(_, ext)| ext)
                .unwrap_or("")
        }
    }

    #[inline]
    pub fn parent_dir(&self, e: &ArenaEntry) -> &str {
        let Some(span) = self.dir_spans.get(e.dir_id as usize) else {
            return "";
        };
        let start = span.off as usize;
        let end = start + span.len as usize;
        self.dir_arena
            .get(start..end)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
    }

    pub fn full_path(&self, e: &ArenaEntry) -> String {
        let dir = self.parent_dir(e);
        let name = self.entry_name(e);
        if dir.is_empty() {
            name.to_string()
        } else if dir.ends_with('\\') {
            format!("{}{}", dir, name)
        } else {
            format!("{}\\{}", dir, name)
        }
    }

    pub fn shrink_to_fit(&mut self) {
        self.dir_arena.shrink_to_fit();
        self.dir_spans.shrink_to_fit();
        self.name_arena.shrink_to_fit();
        self.entries.shrink_to_fit();
    }
}

/// Materialized view of a single search result (at most 2,000 items live in UI = < 0.4 MB!).
#[derive(Debug, Clone)]
pub struct DisplayEntry {
    pub name: String,
    pub parent_dir: String,
    pub path: String,
    pub size: u64,
    pub modified_secs: i64,
    pub category: FileCategory,
    pub is_dir: bool,
    pub is_online: bool,
    pub drive_label: String,
    /// Non-zero in Duplicate Finder mode (e.g., `2` = 2 identical copies found).
    pub dup_group_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Search,
    LargestFiles,
    Duplicates,
}

impl DisplayEntry {
    #[inline]
    pub fn ext(&self) -> &str {
        if self.is_dir {
            ""
        } else {
            self.name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
        }
    }

    #[inline]
    pub fn type_label(&self) -> Cow<'static, str> {
        format_file_type(self.ext(), self.is_dir)
    }
}

/// Human-readable file type label for table badges and inspector details.
pub fn format_file_type(ext: &str, is_dir: bool) -> Cow<'static, str> {
    if is_dir {
        return Cow::Borrowed("Folder");
    }
    let clean = ext.trim();
    if clean.is_empty() {
        return Cow::Borrowed("File");
    }
    let lower = clean.to_ascii_lowercase();
    let known: Option<&'static str> = match lower.as_str() {
        // Microsoft Office & Spreadsheets
        "xlsx" => Some("Excel · XLSX"),
        "xls" => Some("Excel · XLS"),
        "xlsm" => Some("Excel · XLSM"),
        "xlsb" => Some("Excel · XLSB"),
        "ods" => Some("Calc · ODS"),
        "csv" => Some("CSV"),
        "docx" => Some("Word · DOCX"),
        "doc" => Some("Word · DOC"),
        "rtf" => Some("Word · RTF"),
        "odt" => Some("Writer · ODT"),
        "pptx" => Some("PPT · PPTX"),
        "ppt" => Some("PPT · PPT"),
        "odp" => Some("Slides · ODP"),
        "vsdx" => Some("Visio · VSDX"),
        "vsd" => Some("Visio · VSD"),
        "vssx" | "vss" => Some("Visio · VSS"),
        "vstx" | "vst" => Some("Visio · VST"),
        // Common Documents
        "pdf" => Some("PDF"),
        "txt" => Some("TXT"),
        "md" | "markdown" => Some("Markdown"),
        "epub" => Some("EPUB"),
        // Images & Design
        "png" => Some("PNG"),
        "jpg" | "jpeg" => Some("JPG"),
        "webp" => Some("WebP"),
        "gif" => Some("GIF"),
        "svg" => Some("SVG"),
        "bmp" => Some("BMP"),
        "ico" => Some("ICO"),
        "tif" | "tiff" => Some("TIFF"),
        "heic" => Some("HEIC"),
        "raw" => Some("RAW"),
        "psd" => Some("Photoshop"),
        "ai" => Some("Illustrator"),
        "fig" => Some("Figma"),
        // Video & Audio
        "mp4" => Some("MP4"),
        "mkv" => Some("MKV"),
        "mov" => Some("MOV"),
        "avi" => Some("AVI"),
        "webm" => Some("WebM"),
        "m4v" => Some("M4V"),
        "wmv" => Some("WMV"),
        "flv" => Some("FLV"),
        "3gp" => Some("3GP"),
        "mp3" => Some("MP3"),
        "wav" => Some("WAV"),
        "flac" => Some("FLAC"),
        "aac" => Some("AAC"),
        "m4a" => Some("M4A"),
        "ogg" => Some("OGG"),
        "wma" => Some("WMA"),
        "opus" => Some("OPUS"),
        // Archives
        "zip" => Some("ZIP"),
        "rar" => Some("RAR"),
        "7z" => Some("7Z"),
        "tar" => Some("TAR"),
        "gz" => Some("GZ"),
        "bz2" => Some("BZ2"),
        "xz" => Some("XZ"),
        "iso" => Some("ISO"),
        "cab" => Some("CAB"),
        // Code & Config
        "rs" => Some("Rust · RS"),
        "py" => Some("Python · PY"),
        "js" | "mjs" | "cjs" => Some("JS"),
        "ts" | "tsx" => Some("TS"),
        "jsx" => Some("JSX"),
        "java" => Some("Java"),
        "go" => Some("Go"),
        "php" => Some("PHP"),
        "c" => Some("C"),
        "cpp" | "cc" | "cxx" => Some("C++"),
        "cs" => Some("C#"),
        "html" | "htm" => Some("HTML"),
        "css" | "scss" => Some("CSS"),
        "json" => Some("JSON"),
        "yaml" | "yml" => Some("YAML"),
        "toml" => Some("TOML"),
        "xml" => Some("XML"),
        "sql" => Some("SQL"),
        "sh" => Some("Shell"),
        "ini" | "cfg" => Some("Config"),
        "log" => Some("LOG"),
        "env" => Some("ENV"),
        // Executables / System
        "exe" => Some("App · EXE"),
        "msi" => Some("Installer"),
        "dll" => Some("DLL"),
        "bat" | "cmd" => Some("Script · BAT"),
        "ps1" => Some("PowerShell"),
        "lnk" => Some("Shortcut"),
        _ => None,
    };
    if let Some(lbl) = known {
        return Cow::Borrowed(lbl);
    }
    let up = clean.to_ascii_uppercase();
    if up.chars().count() > 10 {
        let prefix: String = up.chars().take(9).collect();
        Cow::Owned(format!("{}…", prefix))
    } else {
        Cow::Owned(up)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndexMethod {
    NtfsMft,
    ParallelWalker,
    CachedOffline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveInfo {
    pub letter: char,
    pub label: String,
    pub fs_type: String,
    pub serial: u32,
    pub kind: DriveKind,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub is_online: bool,
    pub is_scanning: bool,
    pub file_count: usize,
    pub method: IndexMethod,
    pub last_indexed_secs: i64,
}

impl DriveInfo {
    pub fn display_name(&self) -> String {
        if self.label.is_empty() {
            format!("{}:\\", self.letter)
        } else {
            format!("{}: ({})", self.letter, self.label)
        }
    }

    pub fn is_external(&self) -> bool {
        matches!(self.kind, DriveKind::Removable)
    }
}

/// Persisted snapshot for a single volume (schema v4 = contiguous arena).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeSnapshot {
    pub schema_version: u32,
    pub drive: DriveInfo,
    pub data: VolumeData,
}

pub const CACHE_SCHEMA_VERSION: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    FileType,
    Path,
    Size,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub excluded_folders: Vec<String>,
    pub show_offline_drives: bool,
    pub preview_open: bool,
    pub fuzzy_search: bool,
    pub minimize_to_tray: bool,
    pub language: Language,
    pub pinned_paths: Vec<String>,
    pub recent_searches: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            excluded_folders: vec![
                "$Recycle.Bin".to_string(),
                "System Volume Information".to_string(),
                "node_modules".to_string(),
                ".git".to_string(),
                "Windows\\WinSxS".to_string(),
                "Windows\\Temp".to_string(),
                "Windows\\servicing".to_string(),
                "Windows\\SoftwareDistribution".to_string(),
                "Windows\\Installer".to_string(),
                "Windows\\assembly".to_string(),
                "Windows\\System32\\DriverStore".to_string(),
                "ProgramData\\Microsoft\\Windows Defender".to_string(),
                "ProgramData\\Package Cache".to_string(),
                "AppData\\Local\\Temp".to_string(),
                "AppData\\Local\\Packages".to_string(),
                "AppData\\Local\\Microsoft".to_string(),
            ],
            show_offline_drives: true,
            preview_open: true,
            fuzzy_search: true,
            minimize_to_tray: false,
            language: Language::Id,
            pinned_paths: Vec::new(),
            recent_searches: Vec::new(),
        }
    }
}

/// Ask Windows to trim unused heap pages back to OS immediately.
pub fn trim_process_memory() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_timestamp(secs: i64) -> String {
    if secs <= 0 {
        return "-".to_string();
    }
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|dt| {
            let local: chrono::DateTime<chrono::Local> = dt.into();
            local.format("%d/%m/%Y %H:%M").to_string()
        })
        .unwrap_or_else(|| "-".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_entry_is_20_bytes_and_slices_cleanly() {
        assert_eq!(std::mem::size_of::<ArenaEntry>(), 20);
        let mut data = VolumeData::default();
        let dir_id = data.push_dir("D:\\Projects");
        data.push_entry("Laporan_2026.PDF", dir_id, 2048, 1700000000, false);
        let e = data.entries[0];
        assert_eq!(data.entry_name(&e), "Laporan_2026.PDF");
        assert_eq!(data.entry_ext(&e), "PDF");
        assert_eq!(data.parent_dir(&e), "D:\\Projects");
        assert_eq!(data.full_path(&e), "D:\\Projects\\Laporan_2026.PDF");
        assert_eq!(e.size_bytes(), 2048);
        assert_eq!(e.category(), FileCategory::Document);
    }

    #[test]
    fn packed_size_handles_bytes_and_terabytes() {
        assert_eq!(unpack_size(pack_size(512)), 512);
        assert_eq!(unpack_size(pack_size(500 * 1024 * 1024)), 500 * 1024 * 1024);
        let five_gb = 5u64 * 1024 * 1024 * 1024;
        assert_eq!(unpack_size(pack_size(five_gb)), five_gb);
    }

    #[test]
    fn format_file_type_labels_common_formats() {
        assert_eq!(format_file_type("", true), "Folder");
        assert_eq!(format_file_type("xlsx", false), "Excel · XLSX");
        assert_eq!(format_file_type("DOCX", false), "Word · DOCX");
        assert_eq!(format_file_type("pdf", false), "PDF");
        assert_eq!(format_file_type("png", false), "PNG");
        assert_eq!(format_file_type("jpeg", false), "JPG");
        assert_eq!(format_file_type("vsdx", false), "Visio · VSDX");
        assert_eq!(format_file_type("dwg", false), "DWG");
        assert_eq!(format_file_type("", false), "File");
        // Verify long non-ASCII extensions truncate safely on UTF-8 char boundaries
        let long_unicode = format_file_type("dokumen_äöü_panjang", false);
        assert!(long_unicode.ends_with('…'));
        assert_eq!(long_unicode.chars().count(), 10);
    }

    #[test]
    fn language_config_backwards_compatible_and_switches() {
        let legacy_json = r#"{"fuzzy_search":true,"preview_open":false}"#;
        let parsed: AppConfig = serde_json::from_str(legacy_json).expect("legacy config parses");
        assert_eq!(parsed.language, Language::Id);
        assert_eq!(parsed.language.toggle(), Language::En);
        assert_eq!(FileCategory::Document.label_in(Language::Id), "Dokumen");
        assert_eq!(FileCategory::Document.label_in(Language::En), "Documents");
    }
}
