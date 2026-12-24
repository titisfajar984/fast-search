use crate::indexer::IndexStore;
use crate::model::{DisplayEntry, FileCategory, SortField};
use crate::preview::is_text_ext;
use crate::query::{ParsedQuery, SizeOp};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::time::Instant;

pub struct SearchOutput {
    pub items: Vec<DisplayEntry>,
    pub total_matched: usize,
    pub elapsed_ms: f64,
    pub content_search_active: bool,
}

const MAX_DISPLAY_RESULTS: usize = 2000;
const MAX_CONTENT_CANDIDATES: usize = 2000;
const MAX_CONTENT_FILE_BYTES: u64 = 2 * 1024 * 1024;

pub struct SearchOptions<'a> {
    pub raw_query: &'a str,
    pub chip_category: FileCategory,
    pub selected_drive: Option<char>,
    pub include_offline: bool,
    pub fuzzy_enabled: bool,
    pub pinned_only: bool,
    pub pinned_set: &'a HashSet<String>,
    pub sort_field: SortField,
    pub sort_asc: bool,
}

/// Lightweight 8-byte match handle — ZERO String allocations until AFTER truncating to 2,000 rows!
#[derive(Clone, Copy)]
struct MatchRef {
    vol_idx: u16,
    entry_idx: u32,
    score: i16,
}

/// Ultra-low-RAM parallel search:
/// Evaluates millions of arena entries with ZERO heap allocations, sorts 8-byte handles,
/// truncates to 2,000, and ONLY materializes `DisplayEntry` for the final 2,000 visible items (< 0.4 MB)!
pub fn execute_search(store: &IndexStore, opts: &SearchOptions<'_>) -> SearchOutput {
    let start = Instant::now();
    let parsed = ParsedQuery::parse(opts.raw_query);

    let effective_drive = parsed.drive_filter.or(opts.selected_drive);
    let effective_category = parsed.type_filter.unwrap_or(opts.chip_category);
    let parsed_ref = &parsed;

    let volumes: Vec<_> = store
        .volumes
        .values()
        .filter(|v| opts.include_offline || v.drive.is_online)
        .filter(|v| effective_drive.is_none_or(|d| v.drive.letter == d))
        .collect();

    // Fast path when query & filters are empty and default Name sort is active:
    // avoid even allocating a 1M MatchRef vec (takes < 0.2 ms and ~0 MB RAM!).
    let no_query_filters = parsed.text_tokens.is_empty()
        && parsed.extensions.is_empty()
        && parsed.size_filter.is_none()
        && parsed.modified_after.is_none()
        && parsed.content_query.is_none()
        && !opts.pinned_only
        && effective_category == FileCategory::All
        && opts.sort_field == SortField::Name
        && opts.sort_asc;

    if no_query_filters {
        let total_matched: usize = volumes.iter().map(|v| v.data.entries.len()).sum();
        let mut items = Vec::with_capacity(MAX_DISPLAY_RESULTS.min(total_matched));
        for vol in &volumes {
            let is_online = vol.drive.is_online;
            let drive_label = vol.drive.display_name();
            let data = &vol.data;
            for e in &data.entries {
                if items.len() >= MAX_DISPLAY_RESULTS {
                    break;
                }
                items.push(DisplayEntry {
                    name: data.entry_name(e).to_string(),
                    parent_dir: data.parent_dir(e).to_string(),
                    path: data.full_path(e),
                    size: e.size_bytes(),
                    modified_secs: e.modified_secs as i64,
                    category: e.category(),
                    is_dir: e.is_dir(),
                    is_online,
                    drive_label: drive_label.clone(),
                });
            }
            if items.len() >= MAX_DISPLAY_RESULTS {
                break;
            }
        }
        return SearchOutput {
            items,
            total_matched,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            content_search_active: false,
        };
    }

    let mut matches: Vec<MatchRef> = volumes
        .par_iter()
        .enumerate()
        .flat_map_iter(|(vol_idx, vol)| {
            let is_online = vol.drive.is_online;
            let data = &vol.data;
            let v_idx = vol_idx as u16;

            data.entries
                .iter()
                .enumerate()
                .filter_map(move |(entry_idx, e)| {
                    if effective_category != FileCategory::All
                        && e.category() != effective_category
                    {
                        return None;
                    }
                    if parsed_ref.content_query.is_some()
                        && (!is_online || e.is_dir() || !is_text_ext(data.entry_ext(e)))
                    {
                        return None;
                    }
                    if !parsed_ref.extensions.is_empty() {
                        let ext = data.entry_ext(e);
                        if !parsed_ref
                            .extensions
                            .iter()
                            .any(|wanted| wanted.eq_ignore_ascii_case(ext))
                        {
                            return None;
                        }
                    }
                    if let Some((op, threshold)) = parsed_ref.size_filter {
                        let sz = e.size_bytes();
                        match op {
                            SizeOp::Greater if sz < threshold => return None,
                            SizeOp::Less if sz > threshold => return None,
                            _ => {}
                        }
                    }
                    if let Some(after) = parsed_ref.modified_after {
                        let m = e.modified_secs as i64;
                        if m > 0 && m < after {
                            return None;
                        }
                    }

                    let name = data.entry_name(e);
                    let parent = data.parent_dir(e);

                    let mut score: i16 = 0;
                    if !parsed_ref.text_tokens.is_empty() {
                        for tok in &parsed_ref.text_tokens {
                            if name.eq_ignore_ascii_case(tok) {
                                score += 120;
                            } else if starts_with_ascii_icase(name, tok) {
                                score += 75;
                            } else if contains_ascii_icase(name, tok) {
                                score += 40;
                            } else if opts.fuzzy_enabled {
                                if let Some(fscore) = fuzzy_match_score(tok, name) {
                                    score += fscore as i16;
                                } else if contains_ascii_icase(parent, tok) {
                                    score += 12;
                                } else {
                                    return None;
                                }
                            } else if contains_ascii_icase(parent, tok) {
                                score += 12;
                            } else {
                                return None;
                            }
                        }
                    }

                    if opts.pinned_only && !opts.pinned_set.contains(&data.full_path(e)) {
                        return None;
                    }
                    if is_online {
                        score += 5;
                    }

                    Some(MatchRef {
                        vol_idx: v_idx,
                        entry_idx: entry_idx as u32,
                        score,
                    })
                })
        })
        .collect();

    // On-demand bounded content search (`content:"kata kunci"`)
    let content_search_active = parsed.content_query.is_some();
    if let Some(ref needle) = parsed.content_query {
        if matches.len() > MAX_CONTENT_CANDIDATES {
            matches.truncate(MAX_CONTENT_CANDIDATES);
        }
        let needle_lower = needle.to_lowercase();
        matches = matches
            .into_par_iter()
            .filter(|m| {
                let vol = volumes[m.vol_idx as usize];
                let e = &vol.data.entries[m.entry_idx as usize];
                file_contains_text(&vol.data.full_path(e), &needle_lower)
            })
            .collect();
    }

    let total_matched = matches.len();
    let use_relevance = !parsed.text_tokens.is_empty() && opts.sort_field == SortField::Name;

    // Sort 8-byte MatchRefs BEFORE materializing any Strings!
    matches.par_sort_unstable_by(|a, b| {
        if use_relevance {
            let ord = b.score.cmp(&a.score);
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        let va = &volumes[a.vol_idx as usize].data;
        let vb = &volumes[b.vol_idx as usize].data;
        let ea = &va.entries[a.entry_idx as usize];
        let eb = &vb.entries[b.entry_idx as usize];

        let ord = match opts.sort_field {
            SortField::Name => cmp_ascii_icase(va.entry_name(ea), vb.entry_name(eb)),
            SortField::Path => va.parent_dir(ea).cmp(vb.parent_dir(eb)),
            SortField::Size => ea.size_bytes().cmp(&eb.size_bytes()),
            SortField::Modified => ea.modified_secs.cmp(&eb.modified_secs),
        };
        if opts.sort_asc {
            ord
        } else {
            ord.reverse()
        }
    });

    if matches.len() > MAX_DISPLAY_RESULTS {
        matches.truncate(MAX_DISPLAY_RESULTS);
    }

    // Materialize ONLY the top 2,000 DisplayEntry items (< 0.4 MB!)
    let items: Vec<DisplayEntry> = matches
        .into_iter()
        .map(|m| {
            let vol = volumes[m.vol_idx as usize];
            let data = &vol.data;
            let e = &data.entries[m.entry_idx as usize];
            DisplayEntry {
                name: data.entry_name(e).to_string(),
                parent_dir: data.parent_dir(e).to_string(),
                path: data.full_path(e),
                size: e.size_bytes(),
                modified_secs: e.modified_secs as i64,
                category: e.category(),
                is_dir: e.is_dir(),
                is_online: vol.drive.is_online,
                drive_label: vol.drive.display_name(),
            }
        })
        .collect();

    SearchOutput {
        items,
        total_matched,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        content_search_active,
    }
}

#[inline]
fn cmp_ascii_icase(a: &str, b: &str) -> std::cmp::Ordering {
    for (ca, cb) in a.bytes().zip(b.bytes()) {
        let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

#[inline]
fn starts_with_ascii_icase(haystack: &str, needle_lower: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.len() > hb.len() {
        return false;
    }
    hb[..nb.len()].eq_ignore_ascii_case(nb)
}

#[inline]
fn contains_ascii_icase(haystack: &str, needle_lower: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() {
        return true;
    }
    if nb.len() > hb.len() {
        return false;
    }
    let first = nb[0];
    let limit = hb.len() - nb.len();
    for i in 0..=limit {
        if hb[i].to_ascii_lowercase() == first && hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return true;
        }
    }
    false
}

/// Fast, zero-allocation case-insensitive subsequence fuzzy matcher.
pub fn fuzzy_match_score(needle_lower: &str, haystack: &str) -> Option<i32> {
    if needle_lower.len() < 2 || needle_lower.len() > haystack.len() {
        return None;
    }
    let mut n_chars = needle_lower.chars();
    let mut target = n_chars.next()?;
    let mut score: i32 = 0;
    let mut consecutive: i32 = 0;
    let mut prev_sep = true;

    for raw_ch in haystack.chars() {
        let ch = raw_ch.to_ascii_lowercase();
        if ch == target {
            score += 4;
            if prev_sep {
                score += 6;
            }
            if consecutive > 0 {
                score += 4 * consecutive.min(4);
            }
            consecutive += 1;
            match n_chars.next() {
                Some(next) => target = next,
                None => return Some(score.min(35)),
            }
        } else {
            consecutive = 0;
        }
        prev_sep = matches!(ch, '_' | '-' | ' ' | '.' | '\\' | '/');
    }
    None
}

fn file_contains_text(path: &str, needle_lower: &str) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() == 0 || meta.len() > MAX_CONTENT_FILE_BYTES {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut buf = Vec::with_capacity(meta.len().min(64 * 1024) as usize);
    if file.read_to_end(&mut buf).is_err() {
        return false;
    }
    if buf.iter().take(256).any(|&b| b == 0) {
        return false;
    }
    String::from_utf8_lossy(&buf)
        .to_lowercase()
        .contains(needle_lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_abbreviated_names() {
        let s1 = fuzzy_match_score("lapkeu", "Laporan_Keuangan_2026.xlsx");
        assert!(s1.is_some());
        let s2 = fuzzy_match_score("xyz999", "Laporan_Keuangan_2026.xlsx");
        assert!(s2.is_none());
    }

    #[test]
    fn ascii_icase_substring_works() {
        assert!(contains_ascii_icase("C:\\Users\\Downloads\\Tugas_Akhir.PDF", "tugas"));
        assert!(!contains_ascii_icase("C:\\Users\\Downloads\\Foto.png", "tugas"));
    }

    #[test]
    fn search_respects_offline_toggle_and_filters() {
        use crate::indexer::{IndexStore, VolumeState};
        use crate::model::{DriveInfo, DriveKind, IndexMethod, VolumeData};
        use std::sync::Arc;

        let mut store = IndexStore::default();
        let mut online_data = VolumeData::default();
        let d0 = online_data.push_dir("C:\\Docs");
        online_data.push_entry("Laporan_2026.pdf", d0, 5_000_000, 1700000000, false);
        online_data.push_entry("catatan.txt", d0, 128, 1700000000, false);

        let mut offline_data = VolumeData::default();
        let d1 = offline_data.push_dir("E:\\Backup");
        offline_data.push_entry("Laporan_Arsip.pdf", d1, 20_000_000, 1700000000, false);

        store.volumes.insert(
            (1, 'C'),
            VolumeState {
                drive: DriveInfo {
                    letter: 'C',
                    label: "OS".into(),
                    fs_type: "NTFS".into(),
                    serial: 1,
                    kind: DriveKind::Fixed,
                    total_bytes: 100,
                    free_bytes: 50,
                    is_online: true,
                    is_scanning: false,
                    file_count: 2,
                    method: IndexMethod::ParallelWalker,
                    last_indexed_secs: 0,
                },
                data: Arc::new(online_data),
            },
        );
        store.volumes.insert(
            (2, 'E'),
            VolumeState {
                drive: DriveInfo {
                    letter: 'E',
                    label: "ExtHDD".into(),
                    fs_type: "exFAT".into(),
                    serial: 2,
                    kind: DriveKind::Removable,
                    total_bytes: 100,
                    free_bytes: 50,
                    is_online: false,
                    is_scanning: false,
                    file_count: 1,
                    method: IndexMethod::CachedOffline,
                    last_indexed_secs: 0,
                },
                data: Arc::new(offline_data),
            },
        );

        let empty_pins = HashSet::new();
        let res_all = execute_search(
            &store,
            &SearchOptions {
                raw_query: "laporan ext:pdf",
                chip_category: FileCategory::All,
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Size,
                sort_asc: false,
            },
        );
        assert_eq!(res_all.total_matched, 2);
        assert_eq!(res_all.items[0].name, "Laporan_Arsip.pdf"); // Largest first

        let res_online_only = execute_search(
            &store,
            &SearchOptions {
                raw_query: "laporan ext:pdf",
                chip_category: FileCategory::All,
                selected_drive: None,
                include_offline: false,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Name,
                sort_asc: true,
            },
        );
        assert_eq!(res_online_only.total_matched, 1);
        assert_eq!(res_online_only.items[0].name, "Laporan_2026.pdf");
    }
}
