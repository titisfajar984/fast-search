use crate::model::{DriveInfo, DriveKind, IndexMethod};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

// Windows GetDriveTypeW constants
#[cfg(windows)]
const DRIVE_REMOVABLE: u32 = 2;
#[cfg(windows)]
const DRIVE_FIXED: u32 = 3;
#[cfg(windows)]
const DRIVE_REMOTE: u32 = 4;

/// Enumerate all currently mounted Windows drives (internal + external HDD/SSD/USB).
pub fn enumerate_mounted_drives() -> Vec<DriveInfo> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26u32 {
            if (mask & (1 << i)) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{}:\\", letter);
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();

            let dtype = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
            let kind = match dtype {
                DRIVE_FIXED => DriveKind::Fixed,
                DRIVE_REMOVABLE => DriveKind::Removable,
                DRIVE_REMOTE => DriveKind::Network,
                _ => continue, // Skip CD-ROM / RAM disk / unmounted
            };

            let mut vol_name = [0u16; 261];
            let mut fs_name = [0u16; 261];
            let mut serial: u32 = 0;

            let ok = unsafe {
                GetVolumeInformationW(
                    PCWSTR(wide.as_ptr()),
                    Some(&mut vol_name),
                    Some(&mut serial),
                    None,
                    None,
                    Some(&mut fs_name),
                )
            }
            .is_ok();

            if !ok {
                continue; // Drive not ready (e.g., empty card reader)
            }

            let label = utf16_to_string(&vol_name);
            let fs_type = utf16_to_string(&fs_name);

            let mut total_bytes: u64 = 0;
            let mut free_bytes: u64 = 0;
            let _ = unsafe {
                GetDiskFreeSpaceExW(
                    PCWSTR(wide.as_ptr()),
                    None,
                    Some(&mut total_bytes),
                    Some(&mut free_bytes),
                )
            };

            drives.push(DriveInfo {
                letter,
                label,
                fs_type,
                serial,
                kind,
                total_bytes,
                free_bytes,
                is_online: true,
                is_scanning: false,
                file_count: 0,
                method: IndexMethod::ParallelWalker,
                last_indexed_secs: 0,
            });
        }
        drives
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn utf16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}
