use crate::model::{DriveInfo, VolumeData};
#[cfg(all(windows, feature = "ntfs-mft"))]
use std::collections::HashMap;
#[cfg(all(windows, feature = "ntfs-mft"))]
use std::ffi::c_void;

#[cfg(all(windows, feature = "ntfs-mft"))]
use windows::core::PCWSTR;
#[cfg(all(windows, feature = "ntfs-mft"))]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(all(windows, feature = "ntfs-mft"))]
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
#[cfg(all(windows, feature = "ntfs-mft"))]
use windows::Win32::System::IO::DeviceIoControl;
#[cfg(all(windows, feature = "ntfs-mft"))]
use windows::Win32::System::Ioctl::{
    FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL, MFT_ENUM_DATA_V0, USN_JOURNAL_DATA_V0,
    USN_RECORD_V2,
};

/// Ultra-low-RAM NTFS MFT scan into a contiguous `VolumeData` arena.
/// Gated behind the optional `ntfs-mft` Cargo feature so the default public release binary
/// never opens raw disk volume handles (`\\.\C:`), minimizing Windows Defender false positives.
#[cfg(all(windows, feature = "ntfs-mft"))]
pub fn scan_ntfs_mft(
    drive: &DriveInfo,
    excluded_folders: &[String],
) -> Result<VolumeData, String> {
    if !drive.fs_type.eq_ignore_ascii_case("NTFS") {
        return Err("Not an NTFS volume".to_string());
    }

    let handle = open_volume_handle(drive.letter)?;

    let mut journal_data = USN_JOURNAL_DATA_V0::default();
    let mut bytes_returned: u32 = 0;
    let q_res = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_QUERY_USN_JOURNAL,
            None,
            0,
            Some(&mut journal_data as *mut _ as *mut c_void),
            std::mem::size_of::<USN_JOURNAL_DATA_V0>() as u32,
            Some(&mut bytes_returned),
            None,
        )
    };
    if q_res.is_err() {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("USN journal unavailable".to_string());
    }

    let mut enum_data = MFT_ENUM_DATA_V0 {
        StartFileReferenceNumber: 0,
        LowUsn: 0,
        HighUsn: journal_data.NextUsn,
    };

    const BUF_SIZE: usize = 256 * 1024;
    let mut buffer = vec![0u8; BUF_SIZE];

    // Store raw names in a temporary arena too so zero per-record mallocs occur!
    let mut temp_names: Vec<u8> = Vec::with_capacity(8 * 1024 * 1024);
    struct RawRec {
        parent_frn: u64,
        name_off: u32,
        name_len: u16,
        is_dir: bool,
    }
    let mut raw_records: Vec<RawRec> = Vec::with_capacity(65_536);
    let mut dir_map: HashMap<u64, (u64, u32, u16)> = HashMap::with_capacity(16_384);

    loop {
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_ENUM_USN_DATA,
                Some(&enum_data as *const _ as *const c_void),
                std::mem::size_of::<MFT_ENUM_DATA_V0>() as u32,
                Some(buffer.as_mut_ptr() as *mut c_void),
                BUF_SIZE as u32,
                Some(&mut returned),
                None,
            )
        };

        if ok.is_err() || returned <= 8 {
            break;
        }

        let Some(first8) = buffer.get(0..8).and_then(|s| <[u8; 8]>::try_from(s).ok()) else {
            break;
        };
        let next_frn = u64::from_le_bytes(first8);
        let mut offset: usize = 8;
        let limit = (returned as usize).min(BUF_SIZE);

        while offset + std::mem::size_of::<USN_RECORD_V2>() <= limit {
            let rec_ptr = unsafe { buffer.as_ptr().add(offset) as *const USN_RECORD_V2 };
            let rec = unsafe { &*rec_ptr };
            let rec_len = rec.RecordLength as usize;
            if rec_len == 0 || offset + rec_len > limit {
                break;
            }

            let name_off_buf = offset + rec.FileNameOffset as usize;
            let name_bytes = rec.FileNameLength as usize;
            if name_off_buf + name_bytes <= limit && name_bytes >= 2 {
                let u16_slice = unsafe {
                    std::slice::from_raw_parts(
                        buffer.as_ptr().add(name_off_buf) as *const u16,
                        name_bytes / 2,
                    )
                };
                let name = String::from_utf16_lossy(u16_slice);
                let nb = name.as_bytes();
                let name_off = temp_names.len() as u32;
                let name_len = nb.len().min(u16::MAX as usize) as u16;
                temp_names.extend_from_slice(&nb[..name_len as usize]);

                let is_dir = (rec.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                let frn = rec.FileReferenceNumber;
                let parent_frn = rec.ParentFileReferenceNumber;

                if is_dir {
                    dir_map.insert(frn, (parent_frn, name_off, name_len));
                }
                raw_records.push(RawRec {
                    parent_frn,
                    name_off,
                    name_len,
                    is_dir,
                });
            }

            offset += rec_len;
        }

        enum_data.StartFileReferenceNumber = next_frn;
    }

    unsafe {
        let _ = CloseHandle(handle);
    }
    drop(buffer);

    let excluded_lower: Vec<String> = excluded_folders
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let root_prefix = format!("{}:\\", drive.letter);
    let mut frn_to_dir_id: HashMap<u64, Option<u32>> = HashMap::with_capacity(dir_map.len());
    let mut data = VolumeData::default();

    for r in raw_records {
        let dir_id_opt = if let Some(&cached) = frn_to_dir_id.get(&r.parent_frn) {
            cached
        } else {
            let p = resolve_dir_path(r.parent_frn, &dir_map, &temp_names, &root_prefix);
            let p_low = p.to_lowercase();
            let is_excluded = excluded_lower.iter().any(|ex| {
                p_low.contains(&format!("\\{}\\", ex)) || p_low.ends_with(&format!("\\{}", ex))
            });
            let id = if is_excluded {
                None
            } else {
                Some(data.push_dir(&p))
            };
            frn_to_dir_id.insert(r.parent_frn, id);
            id
        };

        let Some(dir_id) = dir_id_opt else {
            continue;
        };

        let start = r.name_off as usize;
        let end = start + r.name_len as usize;
        let name = std::str::from_utf8(&temp_names[start..end]).unwrap_or("");
        if r.is_dir {
            let n_low = name.to_lowercase();
            if excluded_lower.contains(&n_low) {
                continue;
            }
        }

        data.push_entry(name, dir_id, 0, 0, r.is_dir);
    }

    data.shrink_to_fit();
    Ok(data)
}

#[cfg(all(windows, feature = "ntfs-mft"))]
fn open_volume_handle(letter: char) -> Result<HANDLE, String> {
    let vol_path = format!("\\\\.\\{}:", letter);
    let wide: Vec<u16> = vol_path.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(|e| format!("Cannot open volume {} ({})", letter, e))?;
    Ok(handle)
}

#[cfg(all(windows, feature = "ntfs-mft"))]
fn resolve_dir_path(
    frn: u64,
    dir_map: &HashMap<u64, (u64, u32, u16)>,
    temp_names: &[u8],
    root_prefix: &str,
) -> String {
    let mut chain = Vec::new();
    let mut cur = frn;
    let mut guard = 0;
    while let Some(&(parent, off, len)) = dir_map.get(&cur) {
        if guard > 64 || parent == cur {
            break;
        }
        let s = off as usize;
        let e = s + len as usize;
        if let Some(name) = temp_names.get(s..e).and_then(|b| std::str::from_utf8(b).ok()) {
            chain.push(name);
        }
        cur = parent;
        guard += 1;
    }
    chain.reverse();
    if chain.is_empty() {
        root_prefix.to_string()
    } else {
        format!("{}{}", root_prefix, chain.join("\\"))
    }
}

#[cfg(not(all(windows, feature = "ntfs-mft")))]
pub fn scan_ntfs_mft(
    _drive: &DriveInfo,
    _excluded_folders: &[String],
) -> Result<VolumeData, String> {
    Err("NTFS MFT feature disabled in default build".to_string())
}
