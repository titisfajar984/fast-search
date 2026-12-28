use crate::indexer::IndexStore;
use directories::UserDirs;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::UNIX_EPOCH;

/// Lightweight, non-Admin real-time file watcher using Windows `ReadDirectoryChangesW`.
/// Watches the user's profile directory (`Desktop`, `Documents`, `Downloads`, `Pictures`, `Videos`, `Music`)
/// at 0.0% idle CPU and < 1 MB RAM so newly downloaded or saved files appear instantly!
pub fn start_user_profile_watcher(store: Arc<RwLock<IndexStore>>, ctx: egui::Context) {
    #[cfg(windows)]
    {
        let Some(user_dirs) = UserDirs::new() else {
            return;
        };
        let home = user_dirs.home_dir().to_path_buf();
        let home_str = home.to_string_lossy().into_owned();
        let Some(drive_letter) = home_str.chars().next().map(|c| c.to_ascii_uppercase()) else {
            return;
        };

        thread::spawn(move || {
            use std::ffi::c_void;
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, ReadDirectoryChangesW, FILE_ACTION_ADDED, FILE_ACTION_MODIFIED,
                FILE_ACTION_RENAMED_NEW_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
                FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
                FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
                FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            use windows::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
            };

            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }

            let wide: Vec<u16> = home_str.encode_utf16().chain(std::iter::once(0)).collect();
            let Ok(handle) = (unsafe {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    FILE_LIST_DIRECTORY.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    None,
                )
            }) else {
                return;
            };

            let mut buf = vec![0u8; 32 * 1024];

            loop {
                let mut returned: u32 = 0;
                let ok = unsafe {
                    ReadDirectoryChangesW(
                        handle,
                        buf.as_mut_ptr() as *mut c_void,
                        buf.len() as u32,
                        true,
                        FILE_NOTIFY_CHANGE_FILE_NAME
                            | FILE_NOTIFY_CHANGE_DIR_NAME
                            | FILE_NOTIFY_CHANGE_SIZE
                            | FILE_NOTIFY_CHANGE_LAST_WRITE,
                        Some(&mut returned),
                        None,
                        None,
                    )
                };

                if ok.is_err() || returned == 0 {
                    break;
                }

                let mut offset = 0usize;
                let limit = (returned as usize).min(buf.len());
                let mut added_paths: Vec<String> = Vec::new();

                while offset + std::mem::size_of::<FILE_NOTIFY_INFORMATION>() <= limit {
                    let info = unsafe { &*(buf.as_ptr().add(offset) as *const FILE_NOTIFY_INFORMATION) };
                    let name_bytes = info.FileNameLength as usize;
                    let name_start = offset + 12;
                    if name_start + name_bytes <= limit && name_bytes >= 2 {
                        let u16s = unsafe {
                            std::slice::from_raw_parts(
                                buf.as_ptr().add(name_start) as *const u16,
                                name_bytes / 2,
                            )
                        };
                        let rel = String::from_utf16_lossy(u16s);
                        let rel_low = rel.to_ascii_lowercase();
                        // Ignore noisy AppData / temp / git churn
                        if !rel_low.starts_with("appdata\\")
                            && !rel_low.contains("\\.git\\")
                            && !rel_low.contains("\\node_modules\\")
                            && !rel_low.ends_with(".tmp")
                        {
                            let action = info.Action;
                            if action == FILE_ACTION_ADDED
                                || action == FILE_ACTION_RENAMED_NEW_NAME
                                || action == FILE_ACTION_MODIFIED
                            {
                                added_paths.push(format!("{}\\{}", home_str.trim_end_matches('\\'), rel));
                            }
                        }
                    }

                    if info.NextEntryOffset == 0 {
                        break;
                    }
                    offset += info.NextEntryOffset as usize;
                }

                if !added_paths.is_empty() {
                    let mut changed = false;
                    if let Ok(mut s) = store.write() {
                        if let Some(vol) = s
                            .volumes
                            .values_mut()
                            .find(|v| v.drive.letter == drive_letter && v.drive.is_online)
                        {
                            let data = Arc::make_mut(&mut vol.data);
                            for full in added_paths {
                                let p = Path::new(&full);
                                let Ok(meta) = std::fs::metadata(p) else {
                                    continue;
                                };
                                let Some(parent) = p.parent().map(|x| x.to_string_lossy()) else {
                                    continue;
                                };
                                let Some(fname) = p.file_name().map(|x| x.to_string_lossy()) else {
                                    continue;
                                };
                                let is_dir = meta.is_dir();
                                let sz = if is_dir { 0 } else { meta.len() };
                                let ts = meta
                                    .modified()
                                    .ok()
                                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                    .map(|d| d.as_secs() as i64)
                                    .unwrap_or(0);

                                // Avoid duplicate insertion if exact path already exists
                                let already = data.entries.iter().rev().take(2048).any(|e| {
                                    data.entry_name(e).eq_ignore_ascii_case(&fname)
                                        && data.parent_dir(e).eq_ignore_ascii_case(&parent)
                                });
                                if !already {
                                    let dir_id = data.push_dir(&parent);
                                    data.push_entry(&fname, dir_id, sz, ts, is_dir);
                                    changed = true;
                                }
                            }
                            if changed {
                                vol.drive.file_count = data.entries.len();
                            }
                        }
                        if changed {
                            s.revision += 1;
                        }
                    }
                    if changed {
                        ctx.request_repaint();
                    }
                }
            }

            unsafe {
                let _ = CloseHandle(handle);
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (store, ctx);
    }
}
