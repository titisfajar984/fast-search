use flate2::read::DeflateDecoder;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_ARCHIVE_SCAN_ENTRIES: usize = 250;
const MAX_XML_DECOMPRESS_BYTES: usize = 256 * 1024;
const MAX_PREVIEW_TEXT_CHARS: usize = 12_000;

#[derive(Debug, Clone)]
pub struct ArchiveEntryInfo {
    pub name: String,
    pub uncompressed_size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct ArchiveListing {
    pub total_entries: usize,
    pub total_uncompressed: u64,
    pub entries: Vec<ArchiveEntryInfo>,
    pub truncated: bool,
}

struct ZipCdEntry {
    name: String,
    method: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    local_header_offset: u32,
}

/// Pure-Rust, zero-bloat ZIP Central Directory inspector (immune to Zip bombs).
pub fn inspect_zip_archive(path: &Path) -> Option<ArchiveListing> {
    let mut file = File::open(path).ok()?;
    let cd_entries = read_zip_central_directory(&mut file, MAX_ARCHIVE_SCAN_ENTRIES * 4)?;
    let total_entries = cd_entries.len();
    let mut total_uncompressed = 0u64;
    let mut entries = Vec::with_capacity(cd_entries.len().min(100));

    for e in &cd_entries {
        total_uncompressed = total_uncompressed.saturating_add(e.uncompressed_size as u64);
        if entries.len() < 100 {
            let is_dir = e.name.ends_with('/');
            entries.push(ArchiveEntryInfo {
                name: e.name.clone(),
                uncompressed_size: e.uncompressed_size as u64,
                is_dir,
            });
        }
    }

    Some(ArchiveListing {
        total_entries,
        total_uncompressed,
        entries,
        truncated: total_entries > 100,
    })
}

/// Extracts clean, readable text preview directly from `.docx`, `.pptx`, or `.xlsx` files
/// (pure Rust ZIP + XML text extraction, capped at 12,000 chars — fast & ultra-low RAM!).
pub fn extract_office_text_preview(path: &Path, ext_lower: &str) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let cd = read_zip_central_directory(&mut file, 512)?;

    match ext_lower {
        "docx" => {
            let entry = cd.iter().find(|e| e.name.eq_ignore_ascii_case("word/document.xml"))?;
            let xml = read_zip_entry_string(&mut file, entry)?;
            let text = strip_xml_to_text(&xml, &["w:p", "w:br", "w:tr"]);
            if text.trim().is_empty() {
                None
            } else {
                Some(truncate_chars(&text, MAX_PREVIEW_TEXT_CHARS))
            }
        }
        "pptx" => {
            let mut slides: Vec<&ZipCdEntry> = cd
                .iter()
                .filter(|e| {
                    let low = e.name.to_ascii_lowercase();
                    low.starts_with("ppt/slides/slide") && low.ends_with(".xml")
                })
                .collect();
            slides.sort_by_key(|e| extract_trailing_number(&e.name));
            if slides.is_empty() {
                return None;
            }
            let mut out = String::new();
            for (idx, slide) in slides.iter().take(12).enumerate() {
                if let Some(xml) = read_zip_entry_string(&mut file, slide) {
                    let text = strip_xml_to_text(&xml, &["a:p", "a:br"]);
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        if !out.is_empty() {
                            out.push_str("\n\n");
                        }
                        out.push_str(&format!("--- Slide {} ---\n{}", idx + 1, trimmed));
                    }
                }
                if out.len() >= MAX_PREVIEW_TEXT_CHARS {
                    break;
                }
            }
            if out.trim().is_empty() {
                None
            } else {
                Some(truncate_chars(&out, MAX_PREVIEW_TEXT_CHARS))
            }
        }
        "xlsx" => {
            let entry = cd
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case("xl/sharedStrings.xml"))?;
            let xml = read_zip_entry_string(&mut file, entry)?;
            let text = strip_xml_to_text(&xml, &["si"]);
            let lines: Vec<&str> = text
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .take(150)
                .collect();
            if lines.is_empty() {
                None
            } else {
                Some(truncate_chars(&lines.join("\n"), MAX_PREVIEW_TEXT_CHARS))
            }
        }
        _ => None,
    }
}

fn read_zip_central_directory(file: &mut File, max_entries: usize) -> Option<Vec<ZipCdEntry>> {
    let file_len = file.metadata().ok()?.len();
    if file_len < 22 {
        return None;
    }

    // Search the last up to 65 KB for End of Central Directory (EOCD) signature 0x06054b50
    let search_len = file_len.min(65_557) as usize;
    file.seek(SeekFrom::End(-(search_len as i64))).ok()?;
    let mut tail = vec![0u8; search_len];
    file.read_exact(&mut tail).ok()?;

    let mut eocd_pos = None;
    for i in (0..=search_len.saturating_sub(22)).rev() {
        if tail[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = &tail[eocd_pos?..];
    if eocd.len() < 22 {
        return None;
    }

    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_size = u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as u64;

    if cd_size == 0 || cd_size > 16 * 1024 * 1024 || cd_offset + cd_size as u64 > file_len {
        return None;
    }

    file.seek(SeekFrom::Start(cd_offset)).ok()?;
    let mut cd_buf = vec![0u8; cd_size];
    file.read_exact(&mut cd_buf).ok()?;

    let mut out = Vec::with_capacity(total_entries.min(max_entries));
    let mut pos = 0usize;

    while pos + 46 <= cd_buf.len() && out.len() < max_entries {
        if cd_buf[pos..pos + 4] != [0x50, 0x4B, 0x01, 0x02] {
            break;
        }
        let method = u16::from_le_bytes([cd_buf[pos + 10], cd_buf[pos + 11]]);
        let compressed_size =
            u32::from_le_bytes([cd_buf[pos + 20], cd_buf[pos + 21], cd_buf[pos + 22], cd_buf[pos + 23]]);
        let uncompressed_size =
            u32::from_le_bytes([cd_buf[pos + 24], cd_buf[pos + 25], cd_buf[pos + 26], cd_buf[pos + 27]]);
        let name_len = u16::from_le_bytes([cd_buf[pos + 28], cd_buf[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd_buf[pos + 30], cd_buf[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd_buf[pos + 32], cd_buf[pos + 33]]) as usize;
        let local_header_offset =
            u32::from_le_bytes([cd_buf[pos + 42], cd_buf[pos + 43], cd_buf[pos + 44], cd_buf[pos + 45]]);

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > cd_buf.len() {
            break;
        }
        let name = String::from_utf8_lossy(&cd_buf[name_start..name_end]).into_owned();

        out.push(ZipCdEntry {
            name,
            method,
            compressed_size,
            uncompressed_size,
            local_header_offset,
        });

        pos = name_end + extra_len + comment_len;
    }

    Some(out)
}

fn read_zip_entry_string(file: &mut File, entry: &ZipCdEntry) -> Option<String> {
    if entry.compressed_size as usize > 4 * 1024 * 1024 {
        return None;
    }
    file.seek(SeekFrom::Start(entry.local_header_offset as u64))
        .ok()?;
    let mut lfh = [0u8; 30];
    file.read_exact(&mut lfh).ok()?;
    if lfh[0..4] != [0x50, 0x4B, 0x03, 0x04] {
        return None;
    }
    let name_len = u16::from_le_bytes([lfh[26], lfh[27]]) as u64;
    let extra_len = u16::from_le_bytes([lfh[28], lfh[29]]) as u64;
    file.seek(SeekFrom::Current((name_len + extra_len) as i64))
        .ok()?;

    let mut comp = vec![0u8; entry.compressed_size as usize];
    file.read_exact(&mut comp).ok()?;

    let raw = match entry.method {
        0 => {
            if comp.len() > MAX_XML_DECOMPRESS_BYTES {
                comp.truncate(MAX_XML_DECOMPRESS_BYTES);
            }
            comp
        }
        8 => {
            let mut dec = DeflateDecoder::new(&comp[..]);
            let mut out = Vec::with_capacity(
                (entry.uncompressed_size as usize).min(MAX_XML_DECOMPRESS_BYTES),
            );
            let mut limited = dec.by_ref().take(MAX_XML_DECOMPRESS_BYTES as u64);
            let _ = limited.read_to_end(&mut out);
            out
        }
        _ => return None,
    };

    Some(String::from_utf8_lossy(&raw).into_owned())
}

fn strip_xml_to_text(xml: &str, newline_tags: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len().min(MAX_PREVIEW_TEXT_CHARS));
    let mut in_tag = false;
    let mut tag_buf = String::new();

    for ch in xml.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else if ch == '>' && in_tag {
            in_tag = false;
            let trimmed = tag_buf.trim_start_matches('/');
            let tag_name = trimmed.split_whitespace().next().unwrap_or("");
            if tag_buf.starts_with('/') && newline_tags.contains(&tag_name) && !out.ends_with('\n')
            {
                out.push('\n');
            }
        } else if in_tag {
            if tag_buf.len() < 32 {
                tag_buf.push(ch);
            }
        } else {
            out.push(ch);
        }
    }

    decode_xml_entities(&out)
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#10;", "\n")
        .replace("&#13;", "")
}

fn extract_trailing_number(name: &str) -> u32 {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push_str("\n\n... (pratinjau dipotong agar tetap ringan)");
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_docx_xml_cleanly() {
        let xml = "<w:body><w:p><w:r><w:t>Halo &amp; Dunia</w:t></w:r></w:p><w:p><w:r><w:t>Baris 2</w:t></w:r></w:p></w:body>";
        let text = strip_xml_to_text(xml, &["w:p"]);
        assert_eq!(text.trim(), "Halo & Dunia\nBaris 2");
    }
}
