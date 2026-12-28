#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod archive_office;
mod file_ops;
mod indexer;
mod media;
mod model;
mod preview;
mod query;
mod search;
mod tray;
mod ui;

use egui::IconData;
use std::sync::Arc;

fn load_window_icon() -> Option<Arc<IconData>> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(64, 64)
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn configure_lightweight_thread_pool() {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let pool_threads = (cores / 2).clamp(2, 6);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(pool_threads)
        .build_global();
}

/// Prevents duplicate `fast-search.exe` processes.
/// If an instance is already running (even hidden in System Tray), brings its window to the front!
#[cfg(windows)]
fn acquire_single_instance_mutex() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let name: Vec<u16> = "Local\\fast-search-single-instance-v1"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let title: Vec<u16> = "fast-search"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        if let Ok(hwnd) = unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) } {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        return None;
    }
    Some(handle)
}

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    let _instance_guard = match acquire_single_instance_mutex() {
        Some(h) => h,
        None => return Ok(()),
    };

    configure_lightweight_thread_pool();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("fast-search")
        .with_inner_size([1280.0, 780.0])
        .with_min_inner_size([880.0, 540.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        ..Default::default()
    };

    eframe::run_native(
        "fast-search",
        options,
        Box::new(|cc| Ok(Box::new(ui::FastSearchApp::new(cc)))),
    )
}
