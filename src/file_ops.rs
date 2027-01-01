use crate::model::{format_bytes, format_timestamp, DisplayEntry, Language};
use chrono::Local;
use directories::UserDirs;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// Moves a file or folder safely to the Windows Recycle Bin (recoverable — never permanently deletes).
#[cfg(windows)]
pub fn move_to_recycle_bin(path: &str, lang: Language) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };

    if !Path::new(path).exists() {
        return Err(lang
            .t(
                "File atau folder sudah tidak ditemukan.",
                "File or folder no longer exists.",
            )
            .to_string());
    }

    // SHFileOperationW requires a double-null-terminated UTF-16 string.
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd: Default::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        fAnyOperationsAborted: Default::default(),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };

    let code = unsafe { SHFileOperationW(&mut op) };
    if code == 0 && !op.fAnyOperationsAborted.as_bool() {
        Ok(())
    } else {
        Err(match lang {
            Language::Id => format!("Gagal memindahkan ke Recycle Bin (kode {})", code),
            Language::En => format!("Failed to move to Recycle Bin (code {})", code),
        })
    }
}

#[cfg(not(windows))]
pub fn move_to_recycle_bin(_path: &str, lang: Language) -> Result<(), String> {
    Err(lang
        .t(
            "Recycle Bin hanya tersedia di Windows",
            "Recycle Bin is only available on Windows",
        )
        .to_string())
}

/// Validates and renames a file or folder cleanly in-place.
pub fn rename_entry(old_path: &str, new_name: &str, lang: Language) -> Result<String, String> {
    let trimmed = new_name.trim();
    validate_windows_filename(trimmed, lang)?;

    let old = Path::new(old_path);
    let parent = old.parent().ok_or_else(|| {
        lang.t(
            "Tidak dapat menentukan folder induk.",
            "Cannot determine parent folder.",
        )
        .to_string()
    })?;
    let new_path = parent.join(trimmed);

    if new_path == old {
        return Ok(old_path.to_string());
    }
    if new_path.exists() {
        return Err(match lang {
            Language::Id => format!("'{}' sudah ada di folder ini.", trimmed),
            Language::En => format!("'{}' already exists in this folder.", trimmed),
        });
    }

    fs::rename(old, &new_path).map_err(|e| match lang {
        Language::Id => format!("Gagal mengubah nama: {}", e),
        Language::En => format!("Failed to rename: {}", e),
    })?;
    Ok(new_path.to_string_lossy().into_owned())
}

pub fn validate_windows_filename(name: &str, lang: Language) -> Result<(), String> {
    if name.is_empty() {
        return Err(lang
            .t("Nama file tidak boleh kosong.", "File name cannot be empty.")
            .to_string());
    }
    if name == "." || name == ".." || name.ends_with('.') || name.ends_with(' ') {
        return Err(lang
            .t(
                "Nama file tidak valid di Windows.",
                "Invalid file name on Windows.",
            )
            .to_string());
    }
    const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    if name.chars().any(|c| FORBIDDEN.contains(&c) || c.is_control()) {
        return Err(lang
            .t(
                "Nama file mengandung karakter terlarang (< > : \" / \\ | ? *).",
                "File name contains forbidden characters (< > : \" / \\ | ? *).",
            )
            .to_string());
    }
    Ok(())
}

fn export_directory() -> PathBuf {
    if let Some(ud) = UserDirs::new() {
        if let Some(dl) = ud.download_dir() {
            return dl.to_path_buf();
        }
        if let Some(desk) = ud.desktop_dir() {
            return desk.to_path_buf();
        }
        return ud.home_dir().to_path_buf();
    }
    PathBuf::from(".")
}

/// Exports current search/utility results to an Excel-friendly UTF-8 BOM CSV file.
pub fn export_results_csv(items: &[DisplayEntry], lang: Language) -> Result<PathBuf, String> {
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let out_path = export_directory().join(format!("fast-search-export-{}.csv", ts));
    let file = File::create(&out_path).map_err(|e| match lang {
        Language::Id => format!("Gagal membuat CSV: {}", e),
        Language::En => format!("Failed to create CSV: {}", e),
    })?;
    let mut w = BufWriter::new(file);

    // UTF-8 BOM so Microsoft Excel detects UTF-8 automatically
    w.write_all(&[0xEF, 0xBB, 0xBF])
        .map_err(|e| format!("CSV write error: {}", e))?;
    writeln!(
        w,
        "{}",
        lang.t(
            "Nama,Jenis,Lokasi,Path Lengkap,Kategori,Ukuran (Bytes),Ukuran,Diubah,Status",
            "Name,Type,Location,Full Path,Category,Size (Bytes),Size,Modified,Status"
        )
    )
    .map_err(|e| format!("CSV header error: {}", e))?;

    for item in items {
        let size_human = if item.is_dir {
            "Folder".to_string()
        } else {
            format_bytes(item.size)
        };
        let status = if item.is_online { "Online" } else { "Offline" };
        let file_type = item.type_label();
        writeln!(
            w,
            "{},{},{},{},{},{},{},{},{}",
            csv_escape(&item.name),
            csv_escape(&file_type),
            csv_escape(&item.parent_dir),
            csv_escape(&item.path),
            csv_escape(item.category.label_in(lang)),
            item.size,
            csv_escape(&size_human),
            csv_escape(&format_timestamp(item.modified_secs)),
            status
        )
        .map_err(|e| format!("CSV row error: {}", e))?;
    }

    w.flush().map_err(|e| format!("CSV flush error: {}", e))?;
    Ok(out_path)
}

/// Exports current search/utility results to a clean plain-text report.
pub fn export_results_txt(items: &[DisplayEntry], lang: Language) -> Result<PathBuf, String> {
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let out_path = export_directory().join(format!("fast-search-export-{}.txt", ts));
    let file = File::create(&out_path).map_err(|e| match lang {
        Language::Id => format!("Gagal membuat TXT: {}", e),
        Language::En => format!("Failed to create TXT: {}", e),
    })?;
    let mut w = BufWriter::new(file);

    writeln!(
        w,
        "Fast Search Export — {} ({} {})",
        Local::now().format("%d/%m/%Y %H:%M:%S"),
        items.len(),
        lang.t("item", "items")
    )
    .map_err(|e| format!("TXT write error: {}", e))?;
    writeln!(w, "================================================================")
        .map_err(|e| format!("TXT write error: {}", e))?;

    for (i, item) in items.iter().enumerate() {
        let sz = if item.is_dir {
            "Folder".to_string()
        } else {
            format_bytes(item.size)
        };
        let off = if item.is_online { "" } else { " [OFFLINE]" };
        writeln!(
            w,
            "{:>4}. [{}] {} | {} | {}{}",
            i + 1,
            item.type_label(),
            item.path,
            sz,
            format_timestamp(item.modified_secs),
            off
        )
        .map_err(|e| format!("TXT row error: {}", e))?;
    }

    w.flush().map_err(|e| format!("TXT flush error: {}", e))?;
    Ok(out_path)
}

pub fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_escaping_handles_commas_and_quotes() {
        assert_eq!(csv_escape("simple.pdf"), "simple.pdf");
        assert_eq!(csv_escape("a,b.pdf"), "\"a,b.pdf\"");
        assert_eq!(csv_escape("say \"hi\".txt"), "\"say \"\"hi\"\".txt\"");
    }

    #[test]
    fn filename_validation_rejects_illegal_chars() {
        assert!(validate_windows_filename("Laporan_Final_2026.pdf", Language::Id).is_ok());
        assert!(validate_windows_filename("", Language::En).is_err());
        assert!(validate_windows_filename("bad:name.txt", Language::Id).is_err());
        assert!(validate_windows_filename("bad/name.txt", Language::En).is_err());
        assert!(validate_windows_filename("trailing.", Language::Id).is_err());
    }
}
