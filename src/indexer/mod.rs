pub mod cache;
pub mod drives;
pub mod mft;
pub mod walker;

use crate::model::{trim_process_memory, DriveInfo, IndexMethod, VolumeData};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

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
    thread::spawn(move || {
        lower_thread_priority();

        let mut excluded = initial_excluded;

        // 1. Load cached snapshots immediately (instant startup + Offline Index)
        let cached = cache::load_all_snapshots();
        if !cached.is_empty() {
            if let Ok(mut s) = store.write() {
                for mut snap in cached {
                    snap.drive.is_online = false;
                    snap.drive.is_scanning = false;
                    snap.drive.method = IndexMethod::CachedOffline;
                    snap.drive.file_count = snap.data.entries.len();
                    let key = (snap.drive.serial, snap.drive.letter);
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

        // 2. Register ALL mounted drives immediately
        let mut known_online: HashSet<(u32, char)> = HashSet::new();
        let initial_drives = drives::enumerate_mounted_drives();
        if let Ok(mut s) = store.write() {
            for mut d in initial_drives.clone() {
                let key = (d.serial, d.letter);
                known_online.insert(key);
                d.is_online = true;
                d.is_scanning = true;
                let existing = s
                    .volumes
                    .get(&key)
                    .map(|v| Arc::clone(&v.data))
                    .unwrap_or_else(|| Arc::new(VolumeData::default()));
                d.file_count = existing.entries.len();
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
        ctx.request_repaint();

        // Scan drives sequentially in background to keep PEAK RAM ultra-low (50-100 MB)!
        // Non-C drives first (usually smaller & user data), then C:.
        let mut scan_order = initial_drives;
        scan_order.sort_by_key(|d| if d.letter == 'C' { 1 } else { 0 });
        for d in scan_order {
            scan_single_drive_low_ram(d, &excluded, &store, &ctx);
        }

        // 3. Low-CPU watch loop (2.5s interval): commands + external drive hot-plug
        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    IndexCommand::UpdateExcluded(new_ex) => {
                        excluded = new_ex;
                    }
                    IndexCommand::RescanAll { excluded: new_ex } => {
                        excluded = new_ex;
                        let current = drives::enumerate_mounted_drives();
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

            thread::sleep(Duration::from_millis(2500));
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

    // Try NTFS MFT if elevated; otherwise use ultra-low-RAM single-copy streaming FindFirstFileExW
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
                // Pre-reserve arena capacity so Vec doesn't reallocate repeatedly during fast NVMe scans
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

                // Shrink to exact fit & save snapshot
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
                // Warm cache is already searchable! Build fresh arena cleanly, swap once, drop old!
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
