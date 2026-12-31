use crate::indexer::IndexStore;
use crate::model::{DisplayEntry, FileCategory, SortField, ViewMode};
use crate::preview::is_text_ext;
use crate::query::{ParsedQuery, SizeOp};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::time::Instant;

pub struct SearchOutput {
    pub items: Vec<DisplayEntry>,
    pub total_matched: usize,
    pub elapsed_ms: f64,
    pub content_search_active: bool,
    /// In Duplicates mode, estimated bytes recoverable by keeping 1 copy per group.
    pub reclaimable_bytes: u64,
    pub duplicate_groups: usize,
}

const MAX_DISPLAY_RESULTS: usize = 2000;
const MAX_CONTENT_CANDIDATES: usize = 2000;
const MAX_CONTENT_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MIN_DUPLICATE_SIZE_BYTES: u64 = 1024; // Ignore tiny <1 KB system/empty files in Duplicate Finder

pub struct SearchOptions<'a> {
    pub raw_query: &'a str,
    pub view_mode: ViewMode,
    pub chip_category: FileCategory,
    /// Optional extension list from sidebar sub-category dropdown (e.g., Word, Excel, Visio, PDF).
    pub sub_extensions: &'a [&'static str],
    pub selected_drive: Option<char>,
    pub include_offline: bool,
    pub fuzzy_enabled: bool,
    pub pinned_only: bool,
    pub pinned_set: &'a HashSet<String>,
    pub sort_field: SortField,
    pub sort_asc: bool,
}

#[derive(Clone, Copy)]
struct MatchRef {
    vol_idx: u16,
    entry_idx: u32,
    score: i16,
    dup_count: u32,
}

/// Ultra-low-RAM parallel search & Stage 5 utilities (Largest Files + Duplicate Finder).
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

    // Stage 5 — Duplicate Finder mode (2-pass low-RAM grouping by case-insensitive name + exact size)
    if opts.view_mode == ViewMode::Duplicates {
        return find_duplicates(&volumes, parsed_ref, opts, start);
    }

    // Fast path for empty Search mode
    let no_query_filters = opts.view_mode == ViewMode::Search
        && parsed.text_tokens.is_empty()
        && parsed.extensions.is_empty()
        && opts.sub_extensions.is_empty()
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
                    dup_group_count: 0,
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
            reclaimable_bytes: 0,
            duplicate_groups: 0,
        };
    }

    let largest_mode = opts.view_mode == ViewMode::LargestFiles;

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
                    if largest_mode && (e.is_dir() || e.size_bytes() == 0) {
                        return None;
                    }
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
                    if !opts.sub_extensions.is_empty() {
                        let ext = data.entry_ext(e);
                        if !opts
                            .sub_extensions
                            .iter()
                            .any(|wanted| wanted.eq_ignore_ascii_case(ext))
                        {
                            return None;
                        }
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
                        dup_count: 0,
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
    let effective_sort = if largest_mode {
        SortField::Size
    } else {
        opts.sort_field
    };
    let effective_asc = if largest_mode { false } else { opts.sort_asc };
    let use_relevance =
        !largest_mode && !parsed.text_tokens.is_empty() && effective_sort == SortField::Name;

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

        let ord = match effective_sort {
            SortField::Name => cmp_ascii_icase(va.entry_name(ea), vb.entry_name(eb)),
            SortField::FileType => match (ea.is_dir(), eb.is_dir()) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                _ => cmp_ascii_icase(va.entry_ext(ea), vb.entry_ext(eb))
                    .then_with(|| cmp_ascii_icase(va.entry_name(ea), vb.entry_name(eb))),
            },
            SortField::Path => va.parent_dir(ea).cmp(vb.parent_dir(eb)),
            SortField::Size => ea.size_bytes().cmp(&eb.size_bytes()),
            SortField::Modified => ea.modified_secs.cmp(&eb.modified_secs),
        };
        if effective_asc {
            ord
        } else {
            ord.reverse()
        }
    });

    if matches.len() > MAX_DISPLAY_RESULTS {
        matches.truncate(MAX_DISPLAY_RESULTS);
    }

    let items = materialize_matches(&volumes, matches);

    SearchOutput {
        items,
        total_matched,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        content_search_active,
        reclaimable_bytes: 0,
        duplicate_groups: 0,
    }
}

/// Fast 2-pass Duplicate Finder:
/// Pass 1 counts `(fnv1a_lower_name, size)` with ZERO heap String allocations.
/// Pass 2 collects only colliding candidates (>= 2), verifies exact `(name_lower, size)`,
/// and ranks groups by wasted bytes (`size * (count - 1)`) descending!
fn find_duplicates(
    volumes: &[&crate::indexer::VolumeState],
    parsed: &ParsedQuery,
    opts: &SearchOptions<'_>,
    start: Instant,
) -> SearchOutput {
    let effective_category = parsed.type_filter.unwrap_or(opts.chip_category);

    // Pass 1: count (hash(name_lower), size_packed) -> u16
    let mut hash_counts: HashMap<(u64, u32), u16> = HashMap::with_capacity(32_768);
    for vol in volumes {
        let data = &vol.data;
        for e in &data.entries {
            if e.is_dir() || e.size_bytes() < MIN_DUPLICATE_SIZE_BYTES {
                continue;
            }
            if effective_category != FileCategory::All && e.category() != effective_category {
                continue;
            }
            let h = fnv1a_icase(data.entry_name(e));
            let c = hash_counts.entry((h, e.size_packed)).or_insert(0);
            *c = c.saturating_add(1);
        }
    }

    // Pass 2: group only real collisions by (name_lower, size_bytes)
    let mut groups: HashMap<(String, u64), Vec<(u16, u32)>> = HashMap::new();
    for (vol_idx, vol) in volumes.iter().enumerate() {
        let data = &vol.data;
        let v_idx = vol_idx as u16;
        for (entry_idx, e) in data.entries.iter().enumerate() {
            if e.is_dir() || e.size_bytes() < MIN_DUPLICATE_SIZE_BYTES {
                continue;
            }
            if effective_category != FileCategory::All && e.category() != effective_category {
                continue;
            }
            let name = data.entry_name(e);
            let h = fnv1a_icase(name);
            if hash_counts.get(&(h, e.size_packed)).copied().unwrap_or(0) < 2 {
                continue;
            }
            if !parsed.text_tokens.is_empty()
                && !parsed
                    .text_tokens
                    .iter()
                    .all(|tok| contains_ascii_icase(name, tok))
            {
                continue;
            }
            if !opts.sub_extensions.is_empty() {
                let ext = data.entry_ext(e);
                if !opts
                    .sub_extensions
                    .iter()
                    .any(|wanted| wanted.eq_ignore_ascii_case(ext))
                {
                    continue;
                }
            }
            if !parsed.extensions.is_empty() {
                let ext = data.entry_ext(e);
                if !parsed
                    .extensions
                    .iter()
                    .any(|wanted| wanted.eq_ignore_ascii_case(ext))
                {
                    continue;
                }
            }
            groups
                .entry((name.to_ascii_lowercase(), e.size_bytes()))
                .or_default()
                .push((v_idx, entry_idx as u32));
        }
    }

    struct DupGroup {
        wasted: u64,
        count: u32,
        refs: Vec<(u16, u32)>,
    }
    let mut dup_groups: Vec<DupGroup> = Vec::new();
    let mut reclaimable_bytes: u64 = 0;
    let mut total_matched: usize = 0;

    for ((_, sz), refs) in groups {
        if refs.len() >= 2 {
            let count = refs.len() as u32;
            let wasted = sz.saturating_mul((refs.len() - 1) as u64);
            reclaimable_bytes = reclaimable_bytes.saturating_add(wasted);
            total_matched += refs.len();
            dup_groups.push(DupGroup {
                wasted,
                count,
                refs,
            });
        }
    }

    // Largest reclaimable space first
    dup_groups.sort_unstable_by_key(|g| std::cmp::Reverse(g.wasted));
    let duplicate_groups = dup_groups.len();

    let mut flat: Vec<MatchRef> = Vec::with_capacity(MAX_DISPLAY_RESULTS.min(total_matched));
    'outer: for g in dup_groups {
        for (vol_idx, entry_idx) in g.refs {
            if flat.len() >= MAX_DISPLAY_RESULTS {
                break 'outer;
            }
            flat.push(MatchRef {
                vol_idx,
                entry_idx,
                score: 0,
                dup_count: g.count,
            });
        }
    }

    let items = materialize_matches(volumes, flat);

    SearchOutput {
        items,
        total_matched,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        content_search_active: false,
        reclaimable_bytes,
        duplicate_groups,
    }
}

fn materialize_matches(
    volumes: &[&crate::indexer::VolumeState],
    matches: Vec<MatchRef>,
) -> Vec<DisplayEntry> {
    matches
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
                dup_group_count: m.dup_count,
            }
        })
        .collect()
}

#[inline]
fn fnv1a_icase(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b.to_ascii_lowercase() as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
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
    use crate::indexer::{IndexStore, VolumeState};
    use crate::model::{DriveInfo, DriveKind, IndexMethod, VolumeData};
    use std::sync::Arc;

    fn sample_store() -> IndexStore {
        let mut store = IndexStore::default();
        let mut online_data = VolumeData::default();
        let d0 = online_data.push_dir("C:\\Docs");
        online_data.push_entry("Laporan_2026.pdf", d0, 5_000_000, 1700000000, false);
        online_data.push_entry("catatan.txt", d0, 128, 1700000000, false);

        let mut offline_data = VolumeData::default();
        let d1 = offline_data.push_dir("E:\\Backup");
        offline_data.push_entry("Laporan_Arsip.pdf", d1, 20_000_000, 1700000000, false);
        offline_data.push_entry("Laporan_2026.pdf", d1, 5_000_000, 1700000000, false);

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
                    file_count: 2,
                    method: IndexMethod::CachedOffline,
                    last_indexed_secs: 0,
                },
                data: Arc::new(offline_data),
            },
        );
        store
    }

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
        let store = sample_store();
        let empty_pins = HashSet::new();
        let res_all = execute_search(
            &store,
            &SearchOptions {
                raw_query: "laporan ext:pdf",
                view_mode: ViewMode::Search,
                chip_category: FileCategory::All,
                sub_extensions: &[],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Size,
                sort_asc: false,
            },
        );
        assert_eq!(res_all.total_matched, 3);
        assert_eq!(res_all.items[0].name, "Laporan_Arsip.pdf");

        let res_online_only = execute_search(
            &store,
            &SearchOptions {
                raw_query: "laporan ext:pdf",
                view_mode: ViewMode::Search,
                chip_category: FileCategory::All,
                sub_extensions: &[],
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

    #[test]
    fn largest_and_duplicate_modes_work_accurately() {
        let store = sample_store();
        let empty_pins = HashSet::new();

        let largest = execute_search(
            &store,
            &SearchOptions {
                raw_query: "",
                view_mode: ViewMode::LargestFiles,
                chip_category: FileCategory::All,
                sub_extensions: &[],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Name,
                sort_asc: true,
            },
        );
        assert_eq!(largest.items[0].name, "Laporan_Arsip.pdf");
        assert_eq!(largest.items[0].size, 20_000_000);

        let dups = execute_search(
            &store,
            &SearchOptions {
                raw_query: "",
                view_mode: ViewMode::Duplicates,
                chip_category: FileCategory::All,
                sub_extensions: &[],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Name,
                sort_asc: true,
            },
        );
        assert_eq!(dups.duplicate_groups, 1);
        assert_eq!(dups.total_matched, 2);
        assert_eq!(dups.reclaimable_bytes, 5_000_000);
        assert_eq!(dups.items[0].dup_group_count, 2);
    }

    #[test]
    fn document_subfilter_matches_visio_and_word() {
        let mut store = sample_store();
        let mut data = VolumeData::default();
        let d = data.push_dir("D:\\Diagram");
        data.push_entry("Arsitektur_Jaringan.vsdx", d, 4096, 1700000000, false);
        data.push_entry("Proposal.docx", d, 8192, 1700000000, false);
        store.volumes.insert(
            (3, 'D'),
            VolumeState {
                drive: DriveInfo {
                    letter: 'D',
                    label: "Data".into(),
                    fs_type: "NTFS".into(),
                    serial: 3,
                    kind: DriveKind::Fixed,
                    total_bytes: 100,
                    free_bytes: 50,
                    is_online: true,
                    is_scanning: false,
                    file_count: 2,
                    method: IndexMethod::ParallelWalker,
                    last_indexed_secs: 0,
                },
                data: Arc::new(data),
            },
        );

        let empty_pins = HashSet::new();
        let visio = execute_search(
            &store,
            &SearchOptions {
                raw_query: "",
                view_mode: ViewMode::Search,
                chip_category: FileCategory::Document,
                sub_extensions: &["vsd", "vsdx"],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::Name,
                sort_asc: true,
            },
        );
        assert_eq!(visio.total_matched, 1);
        assert_eq!(visio.items[0].name, "Arsitektur_Jaringan.vsdx");
    }

    #[test]
    fn sort_by_file_type_groups_folders_then_extensions() {
        let mut store = IndexStore::default();
        let mut data = VolumeData::default();
        let d = data.push_dir("D:\\Work");
        data.push_entry("Budget.xlsx", d, 1024, 1700000000, false);
        data.push_entry("Report.pdf", d, 2048, 1700000000, false);
        data.push_entry("Notes.docx", d, 512, 1700000000, false);
        data.push_entry("Assets", d, 0, 1700000000, true);
        store.volumes.insert(
            (4, 'D'),
            VolumeState {
                drive: DriveInfo {
                    letter: 'D',
                    label: "Work".into(),
                    fs_type: "NTFS".into(),
                    serial: 4,
                    kind: DriveKind::Fixed,
                    total_bytes: 100,
                    free_bytes: 50,
                    is_online: true,
                    is_scanning: false,
                    file_count: 4,
                    method: IndexMethod::ParallelWalker,
                    last_indexed_secs: 0,
                },
                data: Arc::new(data),
            },
        );

        let empty_pins = HashSet::new();
        let res = execute_search(
            &store,
            &SearchOptions {
                raw_query: "",
                view_mode: ViewMode::Search,
                chip_category: FileCategory::All,
                sub_extensions: &[],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::FileType,
                sort_asc: true,
            },
        );
        let labels: Vec<String> = res
            .items
            .iter()
            .map(|i| i.type_label().into_owned())
            .collect();
        assert_eq!(
            labels,
            vec!["Folder", "Word · DOCX", "PDF", "Excel · XLSX"]
        );

        let res_desc = execute_search(
            &store,
            &SearchOptions {
                raw_query: "",
                view_mode: ViewMode::Search,
                chip_category: FileCategory::All,
                sub_extensions: &[],
                selected_drive: None,
                include_offline: true,
                fuzzy_enabled: true,
                pinned_only: false,
                pinned_set: &empty_pins,
                sort_field: SortField::FileType,
                sort_asc: false,
            },
        );
        let desc_labels: Vec<String> = res_desc
            .items
            .iter()
            .map(|i| i.type_label().into_owned())
            .collect();
        assert_eq!(
            desc_labels,
            vec!["Excel · XLSX", "PDF", "Word · DOCX", "Folder"]
        );
    }
}
