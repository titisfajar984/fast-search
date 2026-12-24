use crate::model::{AppConfig, DriveInfo, VolumeData, VolumeSnapshot, CACHE_SCHEMA_VERSION};
use bincode::Options;
use directories::ProjectDirs;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;

const CACHE_MAGIC: [u8; 4] = *b"FSCH";
const MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024; // Hard safety cap against corrupt files

pub fn app_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "fast-search", "fast-search") {
        let dir = proj.data_local_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        dir
    } else {
        let dir = PathBuf::from(".fast-search-data");
        let _ = fs::create_dir_all(&dir);
        dir
    }
}

pub fn cache_dir() -> PathBuf {
    let dir = app_data_dir().join("cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) {
    let path = config_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}

fn volume_cache_path(serial: u32, letter: char) -> PathBuf {
    cache_dir().join(format!("vol_{:08x}_{}.bin", serial, letter))
}

fn bincode_opts() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_CACHE_BYTES)
}

/// Stream-serialize with an explicit 8-byte magic+version header so schema upgrades
/// or corrupted files can NEVER trigger OOM allocations.
pub fn save_volume_snapshot_ref(drive: &DriveInfo, data: &VolumeData) {
    #[derive(serde::Serialize)]
    struct SnapshotRef<'a> {
        schema_version: u32,
        drive: &'a DriveInfo,
        data: &'a VolumeData,
    }

    let path = volume_cache_path(drive.serial, drive.letter);
    let tmp_path = path.with_extension("tmp");
    if let Ok(file) = File::create(&tmp_path) {
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        let header_ok = writer.write_all(&CACHE_MAGIC).is_ok()
            && writer
                .write_all(&CACHE_SCHEMA_VERSION.to_le_bytes())
                .is_ok();
        let payload = SnapshotRef {
            schema_version: CACHE_SCHEMA_VERSION,
            drive,
            data,
        };
        if header_ok && bincode_opts().serialize_into(&mut writer, &payload).is_ok() {
            let _ = writer.flush();
            drop(writer);
            let _ = fs::rename(&tmp_path, &path);
        } else {
            drop(writer);
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

/// Load all persisted volume snapshots from disk.
/// Verifies 8-byte magic + schema version BEFORE deserializing; automatically removes old/corrupt files.
pub fn load_all_snapshots() -> Vec<VolumeSnapshot> {
    let dir = cache_dir();
    let mut snapshots = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return snapshots;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("bin") {
            continue;
        }
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut header = [0u8; 8];
        if reader.read_exact(&mut header).is_err() {
            drop(reader);
            let _ = fs::remove_file(&path);
            continue;
        }
        let magic = &header[0..4];
        let version = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        if magic != CACHE_MAGIC || version != CACHE_SCHEMA_VERSION {
            // Stale or incompatible cache from older version -> safely delete & skip!
            drop(reader);
            let _ = fs::remove_file(&path);
            continue;
        }

        match bincode_opts().deserialize_from::<_, VolumeSnapshot>(reader) {
            Ok(snap) if snap.schema_version == CACHE_SCHEMA_VERSION => {
                snapshots.push(snap);
            }
            _ => {
                let _ = fs::remove_file(&path);
            }
        }
    }
    snapshots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DriveKind, IndexMethod};

    #[test]
    fn snapshot_stream_roundtrip() {
        let drive = DriveInfo {
            letter: 'Z',
            label: "TestExt".to_string(),
            fs_type: "exFAT".to_string(),
            serial: 0xDEAD_BEEF,
            kind: DriveKind::Removable,
            total_bytes: 1_000_000,
            free_bytes: 500_000,
            is_online: true,
            is_scanning: false,
            file_count: 1,
            method: IndexMethod::ParallelWalker,
            last_indexed_secs: 1700000000,
        };
        let mut data = VolumeData::default();
        let dir_id = data.push_dir("Z:\\Backup");
        data.push_entry("doc.pdf", dir_id, 4096, 1700000000, false);
        let snap = VolumeSnapshot {
            schema_version: CACHE_SCHEMA_VERSION,
            drive,
            data,
        };
        let bytes = bincode_opts().serialize(&snap).expect("serialize");
        let decoded: VolumeSnapshot = bincode_opts().deserialize(&bytes).expect("deserialize");
        assert_eq!(decoded.schema_version, CACHE_SCHEMA_VERSION);
        assert_eq!(decoded.data.entries.len(), 1);
        assert_eq!(
            decoded.data.full_path(&decoded.data.entries[0]),
            "Z:\\Backup\\doc.pdf"
        );
    }

    #[test]
    fn corrupt_or_legacy_cache_header_is_rejected_without_oom() {
        // Simulates legacy/corrupt bytes that previously triggered a 1.3-exabyte OOM abort
        let garbage: [u8; 16] = [
            0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x12,
            0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x00, 0x00, 0x00,
        ];
        assert_ne!(&garbage[0..4], &CACHE_MAGIC);
        let res = bincode_opts().deserialize::<VolumeSnapshot>(&garbage);
        assert!(res.is_err());
    }
}
