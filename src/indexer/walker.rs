use crate::model::{DriveInfo, VolumeData};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{FILETIME, HANDLE};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
    WIN32_FIND_DATAW,
};

pub struct RawDirBatch {
    pub dir: String,
    pub items: Vec<(String, u64, i64, bool)>,
}

/// Ultra-low-RAM Windows-native parallel directory scanner using `FindFirstFileExW`.
/// Streams compact batches directly into a SINGLE `VolumeData` (ZERO duplicate RAM copies!).
pub fn walk_drive_into<F>(drive: &DriveInfo, excluded_folders: &[String], on_chunk: F)
where
    F: Fn(&mut Vec<RawDirBatch>) + Send + Sync,
{
    let excluded_lower: Arc<Vec<String>> = Arc::new(
        excluded_folders
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect(),
    );

    let root = format!("{}:\\", drive.letter);
    let queue: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::from([root])));
    let on_chunk = Arc::new(on_chunk);

    let cores = thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let worker_count = (cores / 2).clamp(2, 3); // Keep CPU & RAM gentle on all laptops
    let active_workers = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    thread::scope(|s| {
        for _ in 0..worker_count {
            let queue = Arc::clone(&queue);
            let excluded_lower = Arc::clone(&excluded_lower);
            let on_chunk = Arc::clone(&on_chunk);
            let active_workers = Arc::clone(&active_workers);

            s.spawn(move || {
                #[cfg(windows)]
                unsafe {
                    use windows::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                    };
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }

                let mut pending: Vec<RawDirBatch> = Vec::with_capacity(64);
                let mut pending_count: usize = 0;
                let mut subdirs: Vec<String> = Vec::with_capacity(32);

                loop {
                    let dir = {
                        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(d) = q.pop_front() {
                            active_workers.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            Some(d)
                        } else {
                            None
                        }
                    };

                    let Some(dir_path) = dir else {
                        if active_workers.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                            break;
                        }
                        thread::sleep(std::time::Duration::from_millis(5));
                        continue;
                    };

                    subdirs.clear();
                    let mut items = Vec::with_capacity(32);
                    scan_dir_native(&dir_path, &excluded_lower, &mut items, &mut subdirs);

                    if !subdirs.is_empty() {
                        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                        for sd in subdirs.drain(..) {
                            q.push_back(sd);
                        }
                    }

                    if !items.is_empty() {
                        pending_count += items.len();
                        pending.push(RawDirBatch {
                            dir: dir_path,
                            items,
                        });
                    }

                    active_workers.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);

                    if pending_count >= 2500 {
                        on_chunk(&mut pending);
                        pending.clear();
                        pending_count = 0;
                    }
                }

                if !pending.is_empty() {
                    on_chunk(&mut pending);
                    pending.clear();
                }
            });
        }
    });
}

/// Helper to flush a batch of `RawDirBatch` into a `VolumeData` arena.
pub fn append_batches(data: &mut VolumeData, batches: &mut Vec<RawDirBatch>) {
    for batch in batches.drain(..) {
        let dir_id = data.push_dir(&batch.dir);
        for (name, size, modified_secs, is_dir) in batch.items {
            data.push_entry(&name, dir_id, size, modified_secs, is_dir);
        }
    }
}

#[cfg(windows)]
fn scan_dir_native(
    dir_path: &str,
    excluded_lower: &[String],
    out_items: &mut Vec<(String, u64, i64, bool)>,
    out_subdirs: &mut Vec<String>,
) {
    let pattern = if dir_path.ends_with('\\') {
        format!("{}*", dir_path)
    } else {
        format!("{}\\*", dir_path)
    };
    let wide: Vec<u16> = pattern.encode_utf16().chain(std::iter::once(0)).collect();
    let mut find_data = WIN32_FIND_DATAW::default();

    let handle: HANDLE = match unsafe {
        FindFirstFileExW(
            PCWSTR(wide.as_ptr()),
            FindExInfoBasic,
            &mut find_data as *mut _ as *mut std::ffi::c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    } {
        Ok(h) => h,
        Err(_) => return,
    };

    loop {
        let name_len = find_data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(find_data.cFileName.len());
        let name = String::from_utf16_lossy(&find_data.cFileName[..name_len]);

        if name != "." && name != ".." {
            let attrs = find_data.dwFileAttributes;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
            let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;

            let mut skip = false;
            let full_sub = if is_dir {
                let fp = if dir_path.ends_with('\\') {
                    format!("{}{}", dir_path, name)
                } else {
                    format!("{}\\{}", dir_path, name)
                };
                let name_low = name.to_lowercase();
                let full_low = fp.to_lowercase();
                for ex in excluded_lower {
                    if name_low == *ex
                        || full_low.ends_with(ex)
                        || full_low.contains(&format!("\\{}\\", ex))
                    {
                        skip = true;
                        break;
                    }
                }
                Some(fp)
            } else {
                None
            };

            if !skip {
                let size = if is_dir {
                    0
                } else {
                    ((find_data.nFileSizeHigh as u64) << 32) | (find_data.nFileSizeLow as u64)
                };
                let modified_secs = filetime_to_unix_secs(find_data.ftLastWriteTime);

                out_items.push((name, size, modified_secs, is_dir));

                if let Some(fp) = full_sub {
                    if !is_reparse {
                        out_subdirs.push(fp);
                    }
                }
            }
        }

        if unsafe { FindNextFileW(handle, &mut find_data) }.is_err() {
            break;
        }
    }

    unsafe {
        let _ = FindClose(handle);
    }
}

#[cfg(windows)]
#[inline]
fn filetime_to_unix_secs(ft: FILETIME) -> i64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    const WINDOWS_TO_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
    if ticks <= WINDOWS_TO_UNIX_EPOCH_100NS {
        0
    } else {
        ((ticks - WINDOWS_TO_UNIX_EPOCH_100NS) / 10_000_000) as i64
    }
}

#[cfg(not(windows))]
fn scan_dir_native(
    _dir_path: &str,
    _excluded_lower: &[String],
    _out_items: &mut Vec<(String, u64, i64, bool)>,
    _out_subdirs: &mut Vec<String>,
) {
}
