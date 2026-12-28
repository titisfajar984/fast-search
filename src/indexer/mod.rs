pub mod cache;
pub mod drives;
pub mod mft;
pub mod walker;
pub mod watcher;

use crate::model::{trim_process_memory, DriveInfo, IndexMethod, VolumeData};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

/// Cached snapshots newer than 6 hours skip redundant full-disk scans on startup
/// (real-time watcher keeps user files live at 0% idle CPU & 40-65 MB RAM!).
const CACHE_FRESH_SECS: i64 = 6 * 3600;

#[derive(Default)]
pub struct IndexStore {
    pub volumes: HashMap<(u32, char), VolumeState>,
    pub revision: u64,
}

pub struct VolumeState {
    pub drive: DriveInfo,
    pub data: Arc<VolumeData>,
}

impl IndexStore {
    pub fn total_files(&self, include_offline: bool) -> usize {
        self.volumes
            .values()
            .filter(|v| include_offline || v.drive.is_online)
            .map(|v| v.data.entries.len())
            .sum()
    }

    pub fn drives_sorted(&self) -> Vec<DriveInfo> {
        let mut list: Vec<DriveInfo> = self.volumes.values().map(|v| v.drive.clone()).collect();
        list.sort_by(|a, b| {
            b.is_online
                .cmp(&a.is_online)
                .then_with(|| a.letter.cmp(&b.letter))
        });
        list
    }

    /// Instantly removes a deleted path from the live in-RAM index without rescanning.
    pub fn remove_path(&mut self, full_path: &str) {
        let mut changed = false;
        for vol in self.volumes.values_mut() {
            if !vol.drive.is_online {
                continue;
            }
            let prefix = format!("{}:", vol.drive.letter);
            if !full_path
                .get(0..2)
                .is_some_and(|p| p.eq_ignore_ascii_case(&prefix))
            {
                continue;
            }
            let data = Arc::make_mut(&mut vol.data);
            let before = data.entries.len();
            let mut keep_idx = Vec::with_capacity(before);
            for (i, e) in data.entries.iter().enumerate() {
                if !data.full_path(e).eq_ignore_ascii_case(full_path) {
                    keep_idx.push(i);
                }
            }
            if keep_idx.len() != before {
                let mut new_entries = Vec::with_capacity(keep_idx.len());
                for i in keep_idx {
                    new_entries.push(data.entries[i]);
                }
                data.entries = new_entries;
                vol.drive.file_count = data.entries.len();
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
    }

    /// Instantly updates a renamed path in the live in-RAM index without rescanning.
    pub fn rename_path(&mut self, old_path: &str, new_name: &str) {
        let mut changed = false;
        for vol in self.volumes.values_mut() {
            if !vol.drive.is_online {
                continue;
            }
            let prefix = format!("{}:", vol.drive.letter);
            if !old_path
                .get(0..2)
                .is_some_and(|p| p.eq_ignore_ascii_case(&prefix))
            {
                continue;
            }
            let data = Arc::make_mut(&mut vol.data);
            let found = data
                .entries
                .iter()
                .position(|e| data.full_path(e).eq_ignore_ascii_case(old_path));
            if let Some(idx) = found {
                let old_entry = data.entries[idx];
                data.entries.swap_remove(idx);
                data.push_entry(
                    new_name,
                    old_entry.dir_id,
                    old_entry.size_bytes(),
                    chrono::Utc::now().timestamp(),
                    old_entry.is_dir(),
                );
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
    }
}

pub enum IndexCommand {
    RescanAll { excluded: Vec<String> },
    UpdateExcluded(Vec<String>),
}

fn lower_thread_priority() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

pub fn start_background_indexer(
    store: Arc<RwLock<IndexStore>>,
    initial_excluded: Vec<String>,
    cmd_rx: std::sync::mpsc::Receiver<IndexCommand>,
    ctx: egui::Context,
) {
    // Launch zero-CPU non-Admin real-time watcher for User Profile folders
    watcher::start_user_profile_watcher(Arc::clone(&store), ctx.clone());

    thread::spawn(move || {
        lower_thread_priority();

        let mut excluded = initial_excluded;
        let now_ts = chrono::Utc::now().timestamp();

        // 1. Load cached snapshots immediately (instant startup + Offline Index)
        let cached = cache::load_all_snapshots();
        let mut cached_timestamps: HashMap<(u32, char), i64> = HashMap::new();
        if !cached.is_empty() {
            if let Ok(mut s) = store.write() {
                for mut snap in cached {
                    let key = (snap.drive.serial, snap.drive.letter);
                    cached_timestamps.insert(key, snap.drive.last_indexed_secs);
                    snap.drive.is_online = false;
                    snap.drive.is_scanning = false;
                    snap.drive.method = IndexMethod::CachedOffline;
                    snap.drive.file_count = snap.data.entries.len();
                    s.volumes.insert(
                        key,
                        VolumeState {
                            drive: snap.drive,
                            data: Arc::new(snap.data),
                        },
                    );
                }
                s.revision += 1;
            }
            ctx.request_repaint();
        }

        // 2. Register ALL mounted drives immediately; skip redundant scan if cache is fresh (< 6h)!
        let mut known_online: HashSet<(u32, char)> = HashSet::new();
        let initial_drives = drives::enumerate_mounted_drives();
        let mut drives_needing_scan: Vec<DriveInfo> = Vec::new();

        if let Ok(mut s) = store.write() {
            for mut d in initial_drives {
                let key = (d.serial, d.letter);
                known_online.insert(key);
                let existing = s
                    .volumes
                    .get(&key)
                    .map(|v| Arc::clone(&v.data))
                    .unwrap_or_else(|| Arc::new(VolumeData::default()));
                let last_ts = cached_timestamps.get(&key).copied().unwrap_or(0);
                let is_fresh = !existing.entries.is_empty()
                    && last_ts > 0
                    && (now_ts - last_ts).abs() < CACHE_FRESH_SECS;

                d.is_online = true;
                d.is_scanning = !is_fresh;
                d.file_count = existing.entries.len();
                d.last_indexed_secs = last_ts;
                d.method = IndexMethod::ParallelWalker;

                if !is_fresh {
                    drives_needing_scan.push(d.clone());
                }

                s.volumes.insert(
                    key,
                    VolumeState {
                        drive: d,
                        data: existing,
                    },
                );
            }
            s.revision += 1;
        }
        trim_process_memory();
        ctx.request_repaint();

        // Scan only drives without a fresh cache (non-C first, then C)
        drives_needing_scan.sort_by_key(|d| if d.letter == 'C' { 1 } else { 0 });
        for d in drives_needing_scan {
            scan_single_drive_low_ram(d, &excluded, &store, &ctx);
        }

        // 3. Low-CPU watch loop (3s interval): commands + external drive hot-plug
        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    IndexCommand::UpdateExcluded(new_ex) => {
                        excluded = new_ex;
                    }
                    IndexCommand::RescanAll { excluded: new_ex } => {
                        excluded = new_ex;
                        let mut current = drives::enumerate_mounted_drives();
                        current.sort_by_key(|d| if d.letter == 'C' { 1 } else { 0 });
                        for d in current {
                            scan_single_drive_low_ram(d, &excluded, &store, &ctx);
                        }
                    }
                }
            }

            let mounted = drives::enumerate_mounted_drives();
            let mounted_keys: HashSet<(u32, char)> =
                mounted.iter().map(|d| (d.serial, d.letter)).collect();

            let unplugged: Vec<(u32, char)> =
                known_online.difference(&mounted_keys).copied().collect();
            if !unplugged.is_empty() {
                if let Ok(mut s) = store.write() {
                    for key in &unplugged {
                        if let Some(vol) = s.volumes.get_mut(key) {
                            vol.drive.is_online = false;
                            vol.drive.is_scanning = false;
                            vol.drive.method = IndexMethod::CachedOffline;
                        }
                        known_online.remove(key);
                    }
                    s.revision += 1;
                }
                ctx.request_repaint();
            }

            for d in mounted {
                let key = (d.serial, d.letter);
                if !known_online.contains(&key) {
                    known_online.insert(key);
                    scan_single_drive_low_ram(d, &excluded, &store, &ctx);
                }
            }

            thread::sleep(Duration::from_millis(3000));
        }
    });
}

fn scan_single_drive_low_ram(
    mut drive: DriveInfo,
    excluded: &[String],
    store: &Arc<RwLock<IndexStore>>,
    ctx: &egui::Context,
) {
    let key = (drive.serial, drive.letter);
    drive.is_online = true;
    drive.is_scanning = true;

    let had_cache = if let Ok(mut s) = store.write() {
        let existing = s
            .volumes
            .get(&key)
            .map(|v| Arc::clone(&v.data))
            .unwrap_or_else(|| Arc::new(VolumeData::default()));
        let has_items = !existing.entries.is_empty();
        drive.file_count = existing.entries.len();
        s.volumes.insert(
            key,
            VolumeState {
                drive: drive.clone(),
                data: existing,
            },
        );
        s.revision += 1;
        has_items
    } else {
        false
    };
    ctx.request_repaint();

    match mft::scan_ntfs_mft(&drive, excluded) {
        Ok(data) => {
            drive.method = IndexMethod::NtfsMft;
            drive.is_scanning = false;
            drive.file_count = data.entries.len();
            drive.last_indexed_secs = chrono::Utc::now().timestamp();
            let shared = Arc::new(data);
            cache::save_volume_snapshot_ref(&drive, &shared);
            if let Ok(mut s) = store.write() {
                s.volumes.insert(
                    key,
                    VolumeState {
                        drive,
                        data: shared,
                    },
                );
                s.revision += 1;
            }
        }
        Err(_) => {
            drive.method = IndexMethod::ParallelWalker;
            if !had_cache {
                if let Ok(mut s) = store.write() {
                    if let Some(vol) = s.volumes.get_mut(&key) {
                        let v = Arc::make_mut(&mut vol.data);
                        v.entries.reserve(65_536);
                        v.name_arena.reserve(2 * 1024 * 1024);
                        v.dir_arena.reserve(512 * 1024);
                    }
                }
                let last_repaint = std::sync::Mutex::new(Instant::now() - Duration::from_secs(2));
                walker::walk_drive_into(&drive, excluded, |batches| {
                    if let Ok(mut s) = store.write() {
                        if let Some(vol) = s.volumes.get_mut(&key) {
                            let v = Arc::make_mut(&mut vol.data);
                            walker::append_batches(v, batches);
                            vol.drive.file_count = v.entries.len();
                        }
                    }
                    let mut last = last_repaint.lock().unwrap_or_else(|e| e.into_inner());
                    if last.elapsed() >= Duration::from_millis(750) {
                        *last = Instant::now();
                        if let Ok(mut s) = store.write() {
                            s.revision += 1;
                        }
                        ctx.request_repaint();
                    }
                });

                if let Ok(mut s) = store.write() {
                    if let Some(vol) = s.volumes.get_mut(&key) {
                        Arc::make_mut(&mut vol.data).shrink_to_fit();
                        vol.drive.is_scanning = false;
                        vol.drive.file_count = vol.data.entries.len();
                        vol.drive.last_indexed_secs = chrono::Utc::now().timestamp();
                        let d_clone = vol.drive.clone();
                        let data_arc = Arc::clone(&vol.data);
                        s.revision += 1;
                        drop(s);
                        cache::save_volume_snapshot_ref(&d_clone, &data_arc);
                    }
                }
            } else {
                let fresh = std::sync::Mutex::new(VolumeData::default());
                walker::walk_drive_into(&drive, excluded, |batches| {
                    let mut f = fresh.lock().unwrap_or_else(|e| e.into_inner());
                    walker::append_batches(&mut f, batches);
                });
                let mut data = fresh.into_inner().unwrap_or_else(|e| e.into_inner());
                data.shrink_to_fit();
                drive.is_scanning = false;
                drive.file_count = data.entries.len();
                drive.last_indexed_secs = chrono::Utc::now().timestamp();
                let shared = Arc::new(data);
                cache::save_volume_snapshot_ref(&drive, &shared);
                if let Ok(mut s) = store.write() {
                    s.volumes.insert(
                        key,
                        VolumeState {
                            drive,
                            data: shared,
                        },
                    );
                    s.revision += 1;
                }
            }
        }
    }

    trim_process_memory();
    ctx.request_repaint();
}
