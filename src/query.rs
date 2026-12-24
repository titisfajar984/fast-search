use crate::model::FileCategory;
use chrono::{Local, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeOp {
    Greater,
    Less,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedQuery {
    /// Lowercased free-text tokens (all must match name or path, exact/substring/fuzzy).
    pub text_tokens: Vec<String>,
    /// Extension filters, e.g., `ext:pdf` or `*.mp4`.
    pub extensions: Vec<String>,
    /// Drive filter, e.g., `drive:e` or `drive:E:`.
    pub drive_filter: Option<char>,
    /// Size filter, e.g., `size:>100mb`, `size:<5kb`.
    pub size_filter: Option<(SizeOp, u64)>,
    /// Modified-after unix timestamp (seconds), e.g., `dm:today`, `dm:7d`, `dm:30d`.
    pub modified_after: Option<i64>,
    /// Category filter from `type:doc|img|vid|aud|arc|code|dir`.
    pub type_filter: Option<FileCategory>,
    /// On-demand text file content search, e.g., `content:"error 500"` or `content:TODO`.
    pub content_query: Option<String>,
}

impl ParsedQuery {
    pub fn parse(raw: &str) -> Self {
        let mut q = ParsedQuery::default();
        let tokens = split_respecting_quotes(raw);

        for raw_tok in tokens {
            let tok = raw_tok.trim();
            if tok.is_empty() {
                continue;
            }
            let lower = tok.to_lowercase();

            if let Some(rest) = lower.strip_prefix("content:") {
                let cleaned = rest.trim_matches('"').trim();
                if !cleaned.is_empty() {
                    q.content_query = Some(cleaned.to_string());
                }
            } else if let Some(rest) = lower.strip_prefix("ext:") {
                for ext in rest
                    .split(',')
                    .map(|s| s.trim_start_matches('.'))
                    .filter(|s| !s.is_empty())
                {
                    q.extensions.push(ext.to_string());
                }
            } else if let Some(rest) = lower.strip_prefix("*.") {
                if !rest.is_empty() {
                    q.extensions.push(rest.to_string());
                }
            } else if let Some(rest) = lower.strip_prefix("drive:") {
                if let Some(ch) = rest.chars().next() {
                    if ch.is_ascii_alphabetic() {
                        q.drive_filter = Some(ch.to_ascii_uppercase());
                    }
                }
            } else if let Some(rest) = lower.strip_prefix("size:") {
                if let Some(parsed) = parse_size_filter(rest) {
                    q.size_filter = Some(parsed);
                }
            } else if let Some(rest) = lower.strip_prefix("dm:") {
                if let Some(ts) = parse_date_filter(rest) {
                    q.modified_after = Some(ts);
                }
            } else if let Some(rest) = lower.strip_prefix("type:") {
                q.type_filter = match rest {
                    "dir" | "folder" => Some(FileCategory::Folder),
                    "doc" | "docs" | "dokumen" => Some(FileCategory::Document),
                    "img" | "image" | "gambar" => Some(FileCategory::Image),
                    "vid" | "video" => Some(FileCategory::Video),
                    "aud" | "audio" | "music" => Some(FileCategory::Audio),
                    "arc" | "archive" | "arsip" | "zip" => Some(FileCategory::Archive),
                    "code" | "kode" => Some(FileCategory::Code),
                    _ => None,
                };
            } else {
                q.text_tokens.push(lower.trim_matches('"').to_string());
            }
        }

        q
    }
}

fn split_respecting_quotes(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in s.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_size_filter(s: &str) -> Option<(SizeOp, u64)> {
    let (op, rest) = if let Some(r) = s.strip_prefix('>') {
        (SizeOp::Greater, r)
    } else if let Some(r) = s.strip_prefix('<') {
        (SizeOp::Less, r)
    } else {
        (SizeOp::Greater, s)
    };

    let (num_str, mult): (&str, u64) = if let Some(n) = rest.strip_suffix("gb") {
        (n, 1024 * 1024 * 1024)
    } else if let Some(n) = rest.strip_suffix("mb") {
        (n, 1024 * 1024)
    } else if let Some(n) = rest.strip_suffix("kb") {
        (n, 1024)
    } else if let Some(n) = rest.strip_suffix('b') {
        (n, 1)
    } else {
        (rest, 1024 * 1024)
    };

    let val: f64 = num_str.trim().parse().ok()?;
    if val < 0.0 || !val.is_finite() {
        return None;
    }
    Some((op, (val * mult as f64) as u64))
}

fn parse_date_filter(s: &str) -> Option<i64> {
    let now = Local::now();
    match s {
        "today" | "hariini" => {
            let start = now.date_naive().and_hms_opt(0, 0, 0)?;
            Local
                .from_local_datetime(&start)
                .single()
                .map(|dt| dt.timestamp())
        }
        "yesterday" | "kemarin" => Some(now.timestamp() - 48 * 3600),
        "week" | "thisweek" | "7d" => Some(now.timestamp() - 7 * 86400),
        "month" | "thismonth" | "30d" => Some(now.timestamp() - 30 * 86400),
        "year" | "365d" => Some(now.timestamp() - 365 * 86400),
        _ => {
            if let Some(days_str) = s.strip_suffix('d') {
                let days: i64 = days_str.parse().ok()?;
                return Some(now.timestamp() - days * 86400);
            }
            if let Some(hours_str) = s.strip_suffix('h') {
                let hours: i64 = hours_str.parse().ok()?;
                return Some(now.timestamp() - hours * 3600);
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compound_and_content_query() {
        let q = ParsedQuery::parse(
            "laporan ext:pdf,docx drive:e: size:>10mb dm:7d type:doc content:\"error 500\"",
        );
        assert_eq!(q.text_tokens, vec!["laporan"]);
        assert_eq!(q.extensions, vec!["pdf", "docx"]);
        assert_eq!(q.drive_filter, Some('E'));
        assert_eq!(q.size_filter, Some((SizeOp::Greater, 10 * 1024 * 1024)));
        assert!(q.modified_after.is_some());
        assert_eq!(q.type_filter, Some(FileCategory::Document));
        assert_eq!(q.content_query.as_deref(), Some("error 500"));
    }

    #[test]
    fn handles_malformed_and_edge_case_queries_safely() {
        let empty = ParsedQuery::parse("   ");
        assert!(empty.text_tokens.is_empty());
        assert!(empty.extensions.is_empty());
        assert!(empty.drive_filter.is_none());

        let bad = ParsedQuery::parse("size:>notanumber size:>-5mb dm:invalid drive:123 content:\"unclosed");
        assert!(bad.size_filter.is_none());
        assert!(bad.modified_after.is_none());
        assert!(bad.drive_filter.is_none());
        assert_eq!(bad.content_query.as_deref(), Some("unclosed"));
    }
}
