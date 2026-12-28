use crate::archive_office::{extract_office_text_preview, inspect_zip_archive, ArchiveListing};
use crate::media::{AudioPreviewPlayer, VideoPreviewPlayer};
use crate::model::{DisplayEntry, FileCategory};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::UNIX_EPOCH;

const MAX_TEXT_PREVIEW_BYTES: usize = 64 * 1024;
const MAX_IMAGE_DIM: u32 = 520;
const SHELL_THUMB_DIM: i32 = 384;
const LRU_CAPACITY: usize = 8; // Strict 8-item cache keeps RAM firmly within 40-70 MB

#[derive(Clone)]
pub enum PreviewContent {
    Loading,
    Offline {
        drive_label: String,
    },
    Text {
        snippet: String,
        truncated: bool,
        show_line_numbers: bool,
        header_note: Option<String>,
    },
    Image {
        color_image: egui::ColorImage,
        caption: String,
    },
    PdfPage {
        color_image: egui::ColorImage,
        page_index: u32,
        page_count: u32,
    },
    VideoPlayer,
    AudioPlayer,
    Archive(ArchiveListing),
    Folder {
        item_count: usize,
        children: Vec<(String, bool)>,
        truncated: bool,
    },
    BinaryInfo {
        note: String,
    },
    Error(String),
}

#[derive(Clone)]
pub struct PreviewData {
    pub path: String,
    pub size: u64,
    pub modified_secs: i64,
    pub content: PreviewContent,
}

pub struct PreviewRequest {
    pub generation: u64,
    pub entry: DisplayEntry,
    pub pdf_page: u32,
}

pub struct PreviewResponse {
    pub generation: u64,
    pub data: PreviewData,
}

/// Dedicated async Preview Worker supporting:
/// - Multi-page PDF navigation (native Windows.Data.Pdf, Prev/Next/Scroll)
/// - Live Video playback (native Windows Media Foundation)
/// - Live Audio playback (native Windows MCI)
/// - Office document text preview (.docx/.pptx/.xlsx)
/// - ZIP archive content listing
/// - Images, Code/Logs with line numbers, Folders & Shell Thumbnails
pub struct PreviewController {
    req_tx: Sender<PreviewRequest>,
    res_rx: Receiver<PreviewResponse>,
    generation: Arc<AtomicU64>,
    current_gen: u64,
    pub current: Option<PreviewData>,
    pub current_texture: Option<egui::TextureHandle>,
    current_texture_key: Option<String>,
    pub current_entry: Option<DisplayEntry>,
    pub current_pdf_page: u32,
    pub video: VideoPreviewPlayer,
    pub audio: AudioPreviewPlayer,
    cache: HashMap<String, PreviewData>,
    cache_order: VecDeque<String>,
}

impl PreviewController {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<PreviewRequest>();
        let (res_tx, res_rx) = mpsc::channel::<PreviewResponse>();
        let generation = Arc::new(AtomicU64::new(0));
        let gen_worker = Arc::clone(&generation);
        let ctx_worker = ctx.clone();

        thread::spawn(move || {
            #[cfg(windows)]
            unsafe {
                use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
                use windows::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                };
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }

            while let Ok(mut req) = req_rx.recv() {
                while let Ok(newer) = req_rx.try_recv() {
                    req = newer;
                }
                if req.generation != gen_worker.load(Ordering::Relaxed) {
                    continue;
                }

                let data = build_preview(&req, &gen_worker);
                if req.generation == gen_worker.load(Ordering::Relaxed) {
                    let _ = res_tx.send(PreviewResponse {
                        generation: req.generation,
                        data,
                    });
                    ctx_worker.request_repaint();
                }
            }

            #[cfg(windows)]
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        });

        Self {
            req_tx,
            res_rx,
            generation,
            current_gen: 0,
            current: None,
            current_texture: None,
            current_texture_key: None,
            current_entry: None,
            current_pdf_page: 0,
            video: VideoPreviewPlayer::new(ctx),
            audio: AudioPreviewPlayer::default(),
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
        }
    }

    pub fn release_memory(&mut self) {
        self.video.stop_and_release();
        self.audio.stop();
        self.current_texture = None;
        self.current_texture_key = None;
        self.cache.clear();
        self.cache_order.clear();
    }

    pub fn invalidate_path(&mut self, path: &str) {
        self.cache.retain(|k, _| !k.starts_with(path));
        if self.current.as_ref().map(|c| c.path.as_str()) == Some(path) {
            self.video.stop_and_release();
            self.audio.stop();
            self.current = None;
            self.current_texture = None;
            self.current_texture_key = None;
        }
    }

    pub fn request(&mut self, entry: &DisplayEntry) {
        if self.current.as_ref().map(|c| c.path.as_str()) == Some(entry.path.as_str()) {
            return;
        }

        self.video.stop_and_release();
        self.audio.stop();
        self.current_entry = Some(entry.clone());
        self.current_pdf_page = 0;

        // Direct interactive video / audio players
        if entry.is_online && !entry.is_dir {
            let ext = entry.ext().to_ascii_lowercase();
            if is_playable_video(&ext) {
                self.generation.fetch_add(1, Ordering::Relaxed);
                self.video.load(&entry.path);
                self.current = Some(PreviewData {
                    path: entry.path.clone(),
                    size: entry.size,
                    modified_secs: entry.modified_secs,
                    content: PreviewContent::VideoPlayer,
                });
                return;
            }
            if is_playable_audio(&ext) {
                self.generation.fetch_add(1, Ordering::Relaxed);
                self.audio.load(&entry.path);
                self.current = Some(PreviewData {
                    path: entry.path.clone(),
                    size: entry.size,
                    modified_secs: entry.modified_secs,
                    content: PreviewContent::AudioPlayer,
                });
                return;
            }
        }

        self.request_with_page(entry, 0);
    }

    pub fn request_pdf_page(&mut self, page_index: u32) {
        let Some(entry) = self.current_entry.clone() else {
            return;
        };
        self.current_pdf_page = page_index;
        self.request_with_page(&entry, page_index);
    }

    fn request_with_page(&mut self, entry: &DisplayEntry, pdf_page: u32) {
        let next_gen = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.current_gen = next_gen;

        let cache_key = cache_key_for(&entry.path, pdf_page);
        if entry.is_online {
            if let Some(cached) = self.cache.get(&cache_key).cloned() {
                self.current = Some(cached);
                return;
            }
        }

        self.current = Some(PreviewData {
            path: entry.path.clone(),
            size: entry.size,
            modified_secs: entry.modified_secs,
            content: if entry.is_online {
                PreviewContent::Loading
            } else {
                PreviewContent::Offline {
                    drive_label: entry.drive_label.clone(),
                }
            },
        });

        if entry.is_online {
            let _ = self.req_tx.send(PreviewRequest {
                generation: next_gen,
                entry: entry.clone(),
                pdf_page,
            });
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.video.poll(ctx);
        self.audio.poll(ctx);

        while let Ok(res) = self.res_rx.try_recv() {
            if res.generation == self.current_gen {
                if !matches!(
                    res.data.content,
                    PreviewContent::Loading | PreviewContent::Error(_)
                ) {
                    let page = match res.data.content {
                        PreviewContent::PdfPage { page_index, .. } => page_index,
                        _ => 0,
                    };
                    let key = cache_key_for(&res.data.path, page);
                    if !self.cache.contains_key(&key) {
                        self.cache_order.push_back(key.clone());
                        if self.cache_order.len() > LRU_CAPACITY {
                            if let Some(old) = self.cache_order.pop_front() {
                                self.cache.remove(&old);
                            }
                        }
                    }
                    self.cache.insert(key, res.data.clone());
                }
                self.current = Some(res.data);
            }
        }

        if let Some(ref data) = self.current {
            match &data.content {
                PreviewContent::Image { color_image, .. } => {
                    let key = format!("img:{}", data.path);
                    if self.current_texture_key.as_deref() != Some(key.as_str()) {
                        let tex = ctx.load_texture(
                            "preview_active_image",
                            color_image.clone(),
                            egui::TextureOptions::LINEAR,
                        );
                        self.current_texture = Some(tex);
                        self.current_texture_key = Some(key);
                    }
                }
                PreviewContent::PdfPage {
                    color_image,
                    page_index,
                    ..
                } => {
                    let key = format!("pdf:{}:{}", data.path, page_index);
                    if self.current_texture_key.as_deref() != Some(key.as_str()) {
                        let tex = ctx.load_texture(
                            "preview_active_image",
                            color_image.clone(),
                            egui::TextureOptions::LINEAR,
                        );
                        self.current_texture = Some(tex);
                        self.current_texture_key = Some(key);
                    }
                }
                _ => {}
            }
        }
    }
}

fn cache_key_for(path: &str, pdf_page: u32) -> String {
    if pdf_page == 0 {
        path.to_string()
    } else {
        format!("{}#p{}", path, pdf_page)
    }
}

fn build_preview(req: &PreviewRequest, active_gen: &AtomicU64) -> PreviewData {
    let path_str = &req.entry.path;
    let path = Path::new(path_str);

    if !req.entry.is_online {
        return PreviewData {
            path: path_str.clone(),
            size: req.entry.size,
            modified_secs: req.entry.modified_secs,
            content: PreviewContent::Offline {
                drive_label: req.entry.drive_label.clone(),
            },
        };
    }

    let (size, modified_secs) = match fs::metadata(path) {
        Ok(m) => {
            let sz = if m.is_dir() { 0 } else { m.len() };
            let ts = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(req.entry.modified_secs);
            (sz, ts)
        }
        Err(e) => {
            return PreviewData {
                path: path_str.clone(),
                size: req.entry.size,
                modified_secs: req.entry.modified_secs,
                content: PreviewContent::Error(format!("Tidak dapat mengakses file: {}", e)),
            };
        }
    };

    if active_gen.load(Ordering::Relaxed) != req.generation {
        return PreviewData {
            path: path_str.clone(),
            size,
            modified_secs,
            content: PreviewContent::Loading,
        };
    }

    if req.entry.is_dir {
        let mut children = Vec::new();
        let mut count = 0usize;
        let mut truncated = false;
        if let Ok(rd) = fs::read_dir(path) {
            for item in rd.flatten() {
                count += 1;
                if children.len() < 50 {
                    let name = item.file_name().to_string_lossy().into_owned();
                    let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    children.push((name, is_dir));
                } else {
                    truncated = true;
                }
                if count >= 5000 {
                    truncated = true;
                    break;
                }
            }
        }
        children.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        return PreviewData {
            path: path_str.clone(),
            size,
            modified_secs,
            content: PreviewContent::Folder {
                item_count: count,
                children,
                truncated,
            },
        };
    }

    let ext_lower = req.entry.ext().to_ascii_lowercase();

    // 1. Direct Image decode
    if is_decodable_image(&ext_lower) && size <= 40 * 1024 * 1024 {
        if let Ok(img) = image::open(path) {
            let orig_width = img.width();
            let orig_height = img.height();
            let resized = if orig_width > MAX_IMAGE_DIM || orig_height > MAX_IMAGE_DIM {
                img.thumbnail(MAX_IMAGE_DIM, MAX_IMAGE_DIM)
            } else {
                img
            };
            let rgba = resized.to_rgba8();
            let dim = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(dim, rgba.as_raw());
            return PreviewData {
                path: path_str.clone(),
                size,
                modified_secs,
                content: PreviewContent::Image {
                    color_image,
                    caption: format!("Resolusi asli: {} x {} px", orig_width, orig_height),
                },
            };
        }
    }

    // 2. Multi-page PDF Renderer (native Windows 10/11 Windows.Data.Pdf — zero Adobe Reader needed!)
    if ext_lower == "pdf" && size <= 150 * 1024 * 1024 {
        if let Some((color_image, clamped_page, page_count)) =
            render_pdf_page_windows(path_str, req.pdf_page)
        {
            return PreviewData {
                path: path_str.clone(),
                size,
                modified_secs,
                content: PreviewContent::PdfPage {
                    color_image,
                    page_index: clamped_page,
                    page_count,
                },
            };
        }
    }

    // 3. Office Document Text Preview (.docx, .pptx, .xlsx)
    if matches!(ext_lower.as_str(), "docx" | "pptx" | "xlsx") && size <= 40 * 1024 * 1024 {
        if let Some(snippet) = extract_office_text_preview(path, &ext_lower) {
            return PreviewData {
                path: path_str.clone(),
                size,
                modified_secs,
                content: PreviewContent::Text {
                    snippet,
                    truncated: false,
                    show_line_numbers: false,
                    header_note: Some(format!("Pratinjau Dokumen .{}", ext_lower.to_uppercase())),
                },
            };
        }
    }

    // 4. ZIP Archive Contents Inspector
    if ext_lower == "zip" && size <= 500 * 1024 * 1024 {
        if let Some(listing) = inspect_zip_archive(path) {
            return PreviewData {
                path: path_str.clone(),
                size,
                modified_secs,
                content: PreviewContent::Archive(listing),
            };
        }
    }

    // 5. Text / Code / Log preview (capped at 64 KB with line numbers!)
    if is_text_ext(&ext_lower) {
        if let Ok(mut file) = File::open(path) {
            let mut buf = vec![0u8; MAX_TEXT_PREVIEW_BYTES];
            if let Ok(n) = file.read(&mut buf) {
                buf.truncate(n);
                if !buf.iter().take(512).any(|&b| b == 0) {
                    let snippet = String::from_utf8_lossy(&buf).into_owned();
                    let truncated = size as usize > n;
                    return PreviewData {
                        path: path_str.clone(),
                        size,
                        modified_secs,
                        content: PreviewContent::Text {
                            snippet,
                            truncated,
                            show_line_numbers: true,
                            header_note: None,
                        },
                    };
                }
            }
        }
    }

    // 6. Native Windows Shell Thumbnail fallback (other documents/media)
    if let Some(thumb) = load_windows_shell_thumbnail(path_str, SHELL_THUMB_DIM) {
        let caption = match req.entry.category {
            FileCategory::Document => {
                format!("Pratinjau Dokumen .{}", ext_lower.to_uppercase())
            }
            FileCategory::Video => "Thumbnail Video".to_string(),
            _ => "Thumbnail Pratinjau".to_string(),
        };
        return PreviewData {
            path: path_str.clone(),
            size,
            modified_secs,
            content: PreviewContent::Image {
                color_image: thumb,
                caption,
            },
        };
    }

    let note = match req.entry.category {
        FileCategory::Audio => "File Audio — Klik 'Buka' untuk memutar.",
        FileCategory::Archive => "File Arsip terkompresi — Klik 'Buka' untuk melihat isi.",
        _ => "Pratinjau langsung tidak tersedia untuk format ini. Klik 'Buka' untuk membuka.",
    };

    PreviewData {
        path: path_str.clone(),
        size,
        modified_secs,
        content: PreviewContent::BinaryInfo {
            note: note.to_string(),
        },
    }
}

/// Renders ANY page of a PDF natively using Windows 10/11 built-in `Windows.Data.Pdf`.
#[cfg(windows)]
fn render_pdf_page_windows(path: &str, page_index: u32) -> Option<(egui::ColorImage, u32, u32)> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let hpath = HSTRING::from(path);
    let file = StorageFile::GetFileFromPathAsync(&hpath).ok()?.get().ok()?;
    let doc = PdfDocument::LoadFromFileAsync(&file).ok()?.get().ok()?;
    let page_count = doc.PageCount().ok()?;
    if page_count == 0 {
        return None;
    }

    let clamped = page_index.min(page_count - 1);
    let page = doc.GetPage(clamped).ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let opts = PdfPageRenderOptions::new().ok()?;
    let _ = opts.SetDestinationWidth(540);

    page.RenderWithOptionsToStreamAsync(&stream, &opts)
        .ok()?
        .get()
        .ok()?;

    let stream_size = stream.Size().ok()? as u32;
    if stream_size == 0 || stream_size > 8 * 1024 * 1024 {
        return None;
    }

    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    reader.LoadAsync(stream_size).ok()?.get().ok()?;

    let mut bytes = vec![0u8; stream_size as usize];
    reader.ReadBytes(&mut bytes).ok()?;

    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let dim = [rgba.width() as usize, rgba.height() as usize];
    Some((
        egui::ColorImage::from_rgba_unmultiplied(dim, rgba.as_raw()),
        clamped,
        page_count,
    ))
}

#[cfg(not(windows))]
fn render_pdf_page_windows(_path: &str, _page_index: u32) -> Option<(egui::ColorImage, u32, u32)> {
    None
}

#[cfg(windows)]
fn load_windows_shell_thumbnail(path: &str, max_dim: i32) -> Option<egui::ColorImage> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_THUMBNAILONLY,
    };

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;

    let size = SIZE {
        cx: max_dim,
        cy: max_dim,
    };

    let hbitmap: HBITMAP =
        unsafe { factory.GetImage(size, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK) }.ok()?;

    let result = unsafe {
        let mut bmp = BITMAP::default();
        let got = GetObjectW(
            hbitmap,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut c_void),
        );
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            None
        } else {
            let w = bmp.bmWidth as usize;
            let h = bmp.bmHeight as usize;
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bmp.bmWidth,
                    biHeight: -bmp.bmHeight,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut pixels = vec![0u8; w * h * 4];
            let hdc = CreateCompatibleDC(None);
            let lines = GetDIBits(
                hdc,
                hbitmap,
                0,
                bmp.bmHeight as u32,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(hdc);

            if lines == 0 {
                None
            } else {
                let mut any_alpha = false;
                for px in pixels.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                    if px[3] != 0 {
                        any_alpha = true;
                    }
                }
                if !any_alpha {
                    for px in pixels.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
                Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &pixels))
            }
        }
    };

    unsafe {
        let _ = DeleteObject(hbitmap);
    }

    result
}

#[cfg(not(windows))]
fn load_windows_shell_thumbnail(_path: &str, _max_dim: i32) -> Option<egui::ColorImage> {
    None
}

fn is_decodable_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico")
}

fn is_playable_video(ext: &str) -> bool {
    matches!(ext, "mp4" | "mov" | "m4v" | "wmv" | "avi" | "mkv" | "webm")
}

fn is_playable_audio(ext: &str) -> bool {
    matches!(ext, "mp3" | "wav" | "wma" | "m4a")
}

pub fn is_text_ext(ext: &str) -> bool {
    matches!(
        ext,
        "txt"
            | "md"
            | "rs"
            | "js"
            | "ts"
            | "tsx"
            | "jsx"
            | "py"
            | "c"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "java"
            | "go"
            | "rb"
            | "php"
            | "html"
            | "css"
            | "scss"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "xml"
            | "sql"
            | "sh"
            | "ps1"
            | "bat"
            | "cmd"
            | "ini"
            | "cfg"
            | "log"
            | "csv"
            | "env"
            | "gitignore"
            | "lock"
    )
}
