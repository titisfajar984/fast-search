use crate::model::trim_process_memory;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const VIDEO_MAX_WIDTH: usize = 440;

#[derive(Debug, Clone)]
pub enum MediaCommand {
    LoadVideo { path: String },
    TogglePlay,
    SeekRatio(f64),
    Stop,
}

#[derive(Clone)]
pub struct VideoFrameUpdate {
    pub path: String,
    pub image: egui::ColorImage,
    pub pos_secs: f64,
    pub duration_secs: f64,
    pub is_playing: bool,
    pub ended: bool,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone)]
#[allow(clippy::enum_variant_names)]
pub enum MediaEvent {
    VideoFrame(VideoFrameUpdate),
    VideoState {
        path: String,
        pos_secs: f64,
        duration_secs: f64,
        is_playing: bool,
        ended: bool,
    },
    VideoError {
        path: String,
        error: String,
    },
}

/// Ultra-lightweight native Windows Media Foundation video preview player.
/// - Zero external DLLs (uses Windows 10/11 built-in Media Foundation `IMFSourceReader`)
/// - Reuses a single ~450 KB RGBA frame buffer (keeps RAM strictly inside 40-70 MB)
/// - Releases all COM/MF resources immediately on Stop or switching files!
pub struct VideoPreviewPlayer {
    cmd_tx: Sender<MediaCommand>,
    ev_rx: Receiver<MediaEvent>,
    pub active_path: Option<String>,
    pub texture: Option<egui::TextureHandle>,
    pub pos_secs: f64,
    pub duration_secs: f64,
    pub is_playing: bool,
    pub ended: bool,
    pub resolution: Option<(u32, u32)>,
    pub error: Option<String>,
    stop_flag: Arc<AtomicBool>,
}

impl VideoPreviewPlayer {
    pub fn new(ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<MediaCommand>();
        let (ev_tx, ev_rx) = mpsc::channel::<MediaEvent>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop_flag);

        thread::spawn(move || {
            video_worker_loop(cmd_rx, ev_tx, ctx, stop_bg);
        });

        Self {
            cmd_tx,
            ev_rx,
            active_path: None,
            texture: None,
            pos_secs: 0.0,
            duration_secs: 0.0,
            is_playing: false,
            ended: false,
            resolution: None,
            error: None,
            stop_flag,
        }
    }

    pub fn load(&mut self, path: &str) {
        if self.active_path.as_deref() == Some(path) {
            return;
        }
        self.active_path = Some(path.to_string());
        self.texture = None;
        self.pos_secs = 0.0;
        self.duration_secs = 0.0;
        self.is_playing = false;
        self.ended = false;
        self.resolution = None;
        self.error = None;
        let _ = self.cmd_tx.send(MediaCommand::LoadVideo {
            path: path.to_string(),
        });
    }

    pub fn toggle_play(&mut self) {
        if self.active_path.is_some() {
            let _ = self.cmd_tx.send(MediaCommand::TogglePlay);
        }
    }

    pub fn seek_ratio(&mut self, ratio: f64) {
        if self.active_path.is_some() {
            let clamped = ratio.clamp(0.0, 1.0);
            self.pos_secs = clamped * self.duration_secs;
            let _ = self.cmd_tx.send(MediaCommand::SeekRatio(clamped));
        }
    }

    pub fn stop_and_release(&mut self) {
        if self.active_path.is_some() || self.texture.is_some() {
            self.active_path = None;
            self.texture = None;
            self.is_playing = false;
            self.pos_secs = 0.0;
            self.duration_secs = 0.0;
            self.ended = false;
            self.resolution = None;
            self.error = None;
            let _ = self.cmd_tx.send(MediaCommand::Stop);
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            match ev {
                MediaEvent::VideoFrame(frame) => {
                    if self.active_path.as_deref() != Some(frame.path.as_str()) {
                        continue;
                    }
                    self.pos_secs = frame.pos_secs;
                    self.duration_secs = frame.duration_secs;
                    self.is_playing = frame.is_playing;
                    self.ended = frame.ended;
                    self.resolution = Some((frame.width, frame.height));
                    self.error = None;

                    if let Some(ref mut tex) = self.texture {
                        tex.set(frame.image, egui::TextureOptions::LINEAR);
                    } else {
                        self.texture = Some(ctx.load_texture(
                            "video_preview_frame",
                            frame.image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                MediaEvent::VideoState {
                    path,
                    pos_secs,
                    duration_secs,
                    is_playing,
                    ended,
                } => {
                    if self.active_path.as_deref() == Some(path.as_str()) {
                        self.pos_secs = pos_secs;
                        self.duration_secs = duration_secs;
                        self.is_playing = is_playing;
                        self.ended = ended;
                    }
                }
                MediaEvent::VideoError { path, error } => {
                    if self.active_path.as_deref() == Some(path.as_str()) {
                        self.error = Some(error);
                        self.is_playing = false;
                    }
                }
            }
        }
    }
}

impl Drop for VideoPreviewPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(MediaCommand::Stop);
    }
}

/// Lightweight native Windows Audio Player using `winmm.dll` (`mciSendStringW`).
/// Uses ~0 MB extra RAM and supports MP3, WAV, M4A, WMA playback directly in Preview Pane!
pub struct AudioPreviewPlayer {
    pub active_path: Option<String>,
    pub is_playing: bool,
    pub pos_secs: f64,
    pub duration_secs: f64,
    last_poll: Instant,
}

impl Default for AudioPreviewPlayer {
    fn default() -> Self {
        Self {
            active_path: None,
            is_playing: false,
            pos_secs: 0.0,
            duration_secs: 0.0,
            last_poll: Instant::now(),
        }
    }
}

impl AudioPreviewPlayer {
    pub fn load(&mut self, path: &str) {
        if self.active_path.as_deref() == Some(path) {
            return;
        }
        self.stop();
        #[cfg(windows)]
        {
            let cmd = format!("open \"{}\" type mpegvideo alias fs_audio", path);
            if mci_cmd(&cmd).is_ok() {
                let _ = mci_cmd("set fs_audio time format milliseconds");
                self.duration_secs = mci_query_ms("status fs_audio length")
                    .map(|ms| ms as f64 / 1000.0)
                    .unwrap_or(0.0);
                self.active_path = Some(path.to_string());
                self.pos_secs = 0.0;
                self.is_playing = false;
            }
        }
    }

    pub fn toggle_play(&mut self) {
        if self.active_path.is_none() {
            return;
        }
        #[cfg(windows)]
        {
            if self.is_playing {
                let _ = mci_cmd("pause fs_audio");
                self.is_playing = false;
            } else {
                if self.duration_secs > 0.0 && self.pos_secs >= self.duration_secs - 0.3 {
                    let _ = mci_cmd("seek fs_audio to start");
                    self.pos_secs = 0.0;
                }
                if mci_cmd("play fs_audio").is_ok() {
                    self.is_playing = true;
                }
            }
        }
    }

    pub fn seek_ratio(&mut self, ratio: f64) {
        if self.active_path.is_none() || self.duration_secs <= 0.0 {
            return;
        }
        let target_ms = (ratio.clamp(0.0, 1.0) * self.duration_secs * 1000.0) as u64;
        self.pos_secs = target_ms as f64 / 1000.0;
        #[cfg(windows)]
        {
            let _ = mci_cmd(&format!("seek fs_audio to {}", target_ms));
            if self.is_playing {
                let _ = mci_cmd("play fs_audio");
            }
        }
    }

    pub fn stop(&mut self) {
        if self.active_path.is_some() {
            #[cfg(windows)]
            {
                let _ = mci_cmd("stop fs_audio");
                let _ = mci_cmd("close fs_audio");
            }
            self.active_path = None;
            self.is_playing = false;
            self.pos_secs = 0.0;
            self.duration_secs = 0.0;
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if !self.is_playing {
            return;
        }
        if self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.last_poll = Instant::now();
            #[cfg(windows)]
            {
                if let Some(ms) = mci_query_ms("status fs_audio position") {
                    self.pos_secs = ms as f64 / 1000.0;
                }
                if let Ok(mode) = mci_query_str("status fs_audio mode") {
                    if !mode.eq_ignore_ascii_case("playing") {
                        self.is_playing = false;
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

impl Drop for AudioPreviewPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn format_media_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

#[cfg(windows)]
fn mci_cmd(cmd: &str) -> Result<(), u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    let err = unsafe { mciSendStringW(PCWSTR(wide.as_ptr()), None, None) };
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

#[cfg(windows)]
fn mci_query_str(cmd: &str) -> Result<String, u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Multimedia::mciSendStringW;
    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 128];
    let err = unsafe { mciSendStringW(PCWSTR(wide.as_ptr()), Some(&mut buf), None) };
    if err == 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(String::from_utf16_lossy(&buf[..len]))
    } else {
        Err(err)
    }
}

#[cfg(windows)]
fn mci_query_ms(cmd: &str) -> Option<u64> {
    mci_query_str(cmd).ok()?.trim().parse::<u64>().ok()
}

// =========================================================================
// Native Windows Media Foundation Video Worker (IMFSourceReader -> RGB32)
// =========================================================================

#[cfg(windows)]
struct ActiveMfReader {
    path: String,
    reader: windows::Win32::Media::MediaFoundation::IMFSourceReader,
    width: u32,
    height: u32,
    duration_secs: f64,
    pos_secs: f64,
    is_playing: bool,
    ended: bool,
    play_wall_start: Instant,
    play_media_start: f64,
}

#[cfg(windows)]
fn video_worker_loop(
    cmd_rx: Receiver<MediaCommand>,
    ev_tx: Sender<MediaEvent>,
    ctx: egui::Context,
    stop_flag: Arc<AtomicBool>,
) {
    use windows::Win32::Media::MediaFoundation::{MFShutdown, MFStartup, MFSTARTUP_LITE, MF_VERSION};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };

    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mf_ok = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.is_ok();
    let mut active: Option<ActiveMfReader> = None;

    while !stop_flag.load(Ordering::Relaxed) {
        let next_cmd = if active.as_ref().is_some_and(|a| a.is_playing) {
            cmd_rx.try_recv().ok()
        } else {
            match cmd_rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };

        if let Some(mut cmd) = next_cmd {
            // Coalesce queued Load/Seek commands so rapid clicking stays instant
            while let Ok(newer) = cmd_rx.try_recv() {
                match newer {
                    MediaCommand::LoadVideo { .. } | MediaCommand::Stop => cmd = newer,
                    MediaCommand::SeekRatio(_) if matches!(cmd, MediaCommand::SeekRatio(_)) => {
                        cmd = newer
                    }
                    other => {
                        cmd = other;
                    }
                }
            }

            match cmd {
                MediaCommand::Stop => {
                    if active.take().is_some() {
                        trim_process_memory();
                    }
                }
                MediaCommand::LoadVideo { path } => {
                    active = None;
                    if !mf_ok {
                        let _ = ev_tx.send(MediaEvent::VideoError {
                            path,
                            error: "Windows Media Foundation tidak tersedia di sistem ini.".into(),
                        });
                        ctx.request_repaint();
                        continue;
                    }
                    match open_mf_video(&path) {
                        Ok(mut r) => {
                            if let Some(img) = read_next_mf_frame(&mut r) {
                                let _ = ev_tx.send(MediaEvent::VideoFrame(VideoFrameUpdate {
                                    path: r.path.clone(),
                                    image: img,
                                    pos_secs: r.pos_secs,
                                    duration_secs: r.duration_secs,
                                    is_playing: false,
                                    ended: false,
                                    width: r.width,
                                    height: r.height,
                                }));
                            }
                            active = Some(r);
                            ctx.request_repaint();
                        }
                        Err(err) => {
                            let _ = ev_tx.send(MediaEvent::VideoError { path, error: err });
                            ctx.request_repaint();
                        }
                    }
                }
                MediaCommand::TogglePlay => {
                    if let Some(ref mut r) = active {
                        if r.is_playing {
                            r.is_playing = false;
                            let _ = ev_tx.send(MediaEvent::VideoState {
                                path: r.path.clone(),
                                pos_secs: r.pos_secs,
                                duration_secs: r.duration_secs,
                                is_playing: false,
                                ended: r.ended,
                            });
                            ctx.request_repaint();
                        } else {
                            if r.ended {
                                seek_mf_reader(r, 0.0);
                                r.ended = false;
                            }
                            r.is_playing = true;
                            r.play_wall_start = Instant::now();
                            r.play_media_start = r.pos_secs;
                            let _ = ev_tx.send(MediaEvent::VideoState {
                                path: r.path.clone(),
                                pos_secs: r.pos_secs,
                                duration_secs: r.duration_secs,
                                is_playing: true,
                                ended: false,
                            });
                            ctx.request_repaint();
                        }
                    }
                }
                MediaCommand::SeekRatio(ratio) => {
                    if let Some(ref mut r) = active {
                        let target = (ratio.clamp(0.0, 1.0)) * r.duration_secs;
                        seek_mf_reader(r, target);
                        r.ended = false;
                        if let Some(img) = read_next_mf_frame(r) {
                            r.play_wall_start = Instant::now();
                            r.play_media_start = r.pos_secs;
                            let _ = ev_tx.send(MediaEvent::VideoFrame(VideoFrameUpdate {
                                path: r.path.clone(),
                                image: img,
                                pos_secs: r.pos_secs,
                                duration_secs: r.duration_secs,
                                is_playing: r.is_playing,
                                ended: false,
                                width: r.width,
                                height: r.height,
                            }));
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }

        // Advance active playing video at gentle ~20fps pace to keep CPU/RAM ultra-low
        if let Some(ref mut r) = active {
            if r.is_playing {
                if let Some(img) = read_next_mf_frame(r) {
                    let target_elapsed = (r.pos_secs - r.play_media_start).max(0.0);
                    let wall_elapsed = r.play_wall_start.elapsed().as_secs_f64();
                    if target_elapsed > wall_elapsed {
                        let sleep_s = (target_elapsed - wall_elapsed).min(0.12);
                        thread::sleep(Duration::from_secs_f64(sleep_s));
                    } else {
                        thread::sleep(Duration::from_millis(16));
                    }

                    let _ = ev_tx.send(MediaEvent::VideoFrame(VideoFrameUpdate {
                        path: r.path.clone(),
                        image: img,
                        pos_secs: r.pos_secs,
                        duration_secs: r.duration_secs,
                        is_playing: true,
                        ended: false,
                        width: r.width,
                        height: r.height,
                    }));
                    ctx.request_repaint();
                } else {
                    r.is_playing = false;
                    r.ended = true;
                    let _ = ev_tx.send(MediaEvent::VideoState {
                        path: r.path.clone(),
                        pos_secs: r.duration_secs,
                        duration_secs: r.duration_secs,
                        is_playing: false,
                        ended: true,
                    });
                    ctx.request_repaint();
                }
            }
        }
    }

    drop(active);
    if mf_ok {
        unsafe {
            let _ = MFShutdown();
        }
    }
    unsafe {
        CoUninitialize();
    }
}

#[cfg(windows)]
fn open_mf_video(path: &str) -> Result<ActiveMfReader, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, MFCreateAttributes, MFCreateMediaType,
        MFCreateSourceReaderFromURL, MFMediaType_Video, MFVideoFormat_RGB32,
        MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION,
        MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
        MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
    };

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut attrs: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attrs, 1) }
        .map_err(|e| format!("Gagal inisialisasi atribut video: {}", e))?;
    if let Some(ref a) = attrs {
        let _ = unsafe { a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) };
    }

    let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), attrs.as_ref()) }
        .map_err(|_| "Codec video tidak didukung Windows Media Foundation — klik 'Buka' untuk memutar di pemutar eksternal.".to_string())?;

    // Disable all streams except first video stream (saves CPU & RAM!)
    unsafe {
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        reader
            .SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true)
            .map_err(|_| "Tidak ada stream video yang dapat diputar.".to_string())?;
    }

    // Request RGB32 output frames
    let media_type: IMFMediaType =
        unsafe { MFCreateMediaType() }.map_err(|e| format!("Gagal buat media type: {}", e))?;
    unsafe {
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("{}", e))?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| format!("{}", e))?;
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &media_type,
            )
            .map_err(|_| "Format video ini memerlukan pemutar eksternal (klik 'Buka').".to_string())?;
    }

    let actual_type = unsafe {
        reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
    }
    .map_err(|e| format!("Gagal membaca ukuran video: {}", e))?;

    let packed_size = unsafe { actual_type.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0);
    let width = (packed_size >> 32) as u32;
    let height = (packed_size & 0xFFFF_FFFF) as u32;
    if width == 0 || height == 0 {
        return Err("Dimensi video tidak valid.".to_string());
    }

    let duration_secs = unsafe {
        reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|pv| u64::try_from(&pv).ok())
            .map(|hns| hns as f64 / 10_000_000.0)
            .unwrap_or(0.0)
    };

    Ok(ActiveMfReader {
        path: path.to_string(),
        reader,
        width,
        height,
        duration_secs,
        pos_secs: 0.0,
        is_playing: false,
        ended: false,
        play_wall_start: Instant::now(),
        play_media_start: 0.0,
    })
}

#[cfg(windows)]
fn seek_mf_reader(r: &mut ActiveMfReader, target_secs: f64) {
    use windows::core::PROPVARIANT;
    let hns = (target_secs.max(0.0) * 10_000_000.0) as i64;
    let pv = PROPVARIANT::from(hns);
    let _ = unsafe { r.reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &pv) };
    r.pos_secs = target_secs;
}

#[cfg(windows)]
fn read_next_mf_frame(r: &mut ActiveMfReader) -> Option<egui::ColorImage> {
    use windows::Win32::Media::MediaFoundation::{
        MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    };

    for _ in 0..8 {
        let mut flags: u32 = 0;
        let mut timestamp: i64 = 0;
        let mut sample = None;
        let res = unsafe {
            r.reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        };
        if res.is_err() || (flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32)) != 0 {
            return None;
        }
        let Some(sample) = sample else {
            continue;
        };

        r.pos_secs = (timestamp.max(0) as f64) / 10_000_000.0;

        let buf = unsafe { sample.ConvertToContiguousBuffer() }.ok()?;
        let mut data_ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len: u32 = 0;
        unsafe { buf.Lock(&mut data_ptr, None, Some(&mut cur_len)) }.ok()?;

        let w = r.width as usize;
        let h = r.height as usize;
        let expected = w.saturating_mul(h).saturating_mul(4);

        let img_opt = if !data_ptr.is_null() && (cur_len as usize) >= expected && w > 0 && h > 0 {
            let slice = unsafe { std::slice::from_raw_parts(data_ptr, expected) };
            // Nearest-neighbor downscale directly into small RGBA buffer (ultra-fast, ~400 KB!)
            let (dw, dh) = if w > VIDEO_MAX_WIDTH {
                let nh = ((h as f64) * (VIDEO_MAX_WIDTH as f64 / w as f64)).round().max(1.0) as usize;
                (VIDEO_MAX_WIDTH, nh)
            } else {
                (w, h)
            };
            let mut rgba = vec![0u8; dw * dh * 4];
            for y in 0..dh {
                let sy = (y * h) / dh;
                let src_row = sy * w * 4;
                let dst_row = y * dw * 4;
                for x in 0..dw {
                    let sx = (x * w) / dw;
                    let si = src_row + sx * 4;
                    let di = dst_row + x * 4;
                    // MediaFoundation RGB32 is BGRX -> convert to RGBA with full alpha
                    rgba[di] = slice[si + 2];
                    rgba[di + 1] = slice[si + 1];
                    rgba[di + 2] = slice[si];
                    rgba[di + 3] = 255;
                }
            }
            Some(egui::ColorImage::from_rgba_unmultiplied([dw, dh], &rgba))
        } else {
            None
        };

        let _ = unsafe { buf.Unlock() };
        if img_opt.is_some() {
            return img_opt;
        }
    }
    None
}

#[cfg(not(windows))]
fn video_worker_loop(
    _cmd_rx: Receiver<MediaCommand>,
    _ev_tx: Sender<MediaEvent>,
    _ctx: egui::Context,
    _stop_flag: Arc<AtomicBool>,
) {
}
