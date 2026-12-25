//! Hangul NFC-normalized, ASCII case-insensitive chunked search with exact UTF-8 reverse mapping (R05 / T08).

use crate::SectionId;
use std::collections::HashSet;
use std::ops::Range;

const HANGUL_S_BASE: u32 = 0xAC00;
const HANGUL_L_BASE: u32 = 0x1100;
const HANGUL_L_END: u32 = 0x1112;
const HANGUL_V_BASE: u32 = 0x1161;
const HANGUL_V_END: u32 = 0x1175;
const HANGUL_T_BASE: u32 = 0x11A7; // offset 0 = no trailing consonant
const HANGUL_T_FIRST: u32 = 0x11A8;
const HANGUL_T_END: u32 = 0x11C2;
const HANGUL_V_COUNT: u32 = 21;
const HANGUL_T_COUNT: u32 = 28;
const HANGUL_N_COUNT: u32 = HANGUL_V_COUNT * HANGUL_T_COUNT; // 588
const HANGUL_S_COUNT: u32 = 19 * HANGUL_N_COUNT; // 11172

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub section_id: SectionId,
    pub section_index: usize,
    pub section_title: String,
    pub byte_range: Range<usize>,
    pub excerpt: String,
}

#[derive(Debug, Clone)]
pub struct SearchSectionInput {
    pub section_id: SectionId,
    pub section_index: usize,
    pub title: String,
    pub text: String,
}

struct NormalizedText {
    norm: String,
    /// `(norm_byte_start, orig_byte_start, orig_byte_end)` per emitted normalized char.
    char_spans: Vec<(usize, usize, usize)>,
    orig_len: usize,
}

impl NormalizedText {
    fn map_norm_range(&self, norm_start: usize, norm_end: usize) -> Range<usize> {
        if self.char_spans.is_empty() || norm_start >= norm_end {
            return 0..0;
        }
        let first_idx = self
            .char_spans
            .partition_point(|&(nb, _, _)| nb < norm_start);
        let start_idx = first_idx.min(self.char_spans.len() - 1);
        let last_idx = self
            .char_spans
            .partition_point(|&(nb, _, _)| nb < norm_end)
            .saturating_sub(1)
            .max(start_idx)
            .min(self.char_spans.len() - 1);
        let orig_start = self.char_spans[start_idx].1;
        let orig_end = self.char_spans[last_idx].2.min(self.orig_len);
        orig_start..orig_end.max(orig_start)
    }
}

fn is_l(ch: char) -> bool {
    let u = ch as u32;
    (HANGUL_L_BASE..=HANGUL_L_END).contains(&u)
}

fn is_v(ch: char) -> bool {
    let u = ch as u32;
    (HANGUL_V_BASE..=HANGUL_V_END).contains(&u)
}

fn is_t(ch: char) -> bool {
    let u = ch as u32;
    (HANGUL_T_FIRST..=HANGUL_T_END).contains(&u)
}

fn is_lv(ch: char) -> bool {
    let u = ch as u32;
    (HANGUL_S_BASE..HANGUL_S_BASE + HANGUL_S_COUNT).contains(&u)
        && (u - HANGUL_S_BASE) % HANGUL_T_COUNT == 0
}

/// Normalize a UTF-8 slice using Hangul Jamo NFD->NFC composition and ASCII lowercasing,
/// recording exact original byte ranges for every normalized character.
fn normalize_with_map(input: &str) -> NormalizedText {
    let mut norm = String::with_capacity(input.len());
    let mut char_spans: Vec<(usize, usize, usize)> = Vec::with_capacity(input.chars().count());
    let mut iter = input.char_indices().peekable();

    while let Some((orig_start, ch)) = iter.next() {
        let mut orig_end = orig_start + ch.len_utf8();
        let mut out_ch = ch;

        if is_l(ch)
            && let Some(&(vs, v)) = iter.peek()
            && is_v(v)
        {
            iter.next();
            let l_idx = (ch as u32) - HANGUL_L_BASE;
            let v_idx = (v as u32) - HANGUL_V_BASE;
            let mut s_val = HANGUL_S_BASE + (l_idx * HANGUL_V_COUNT + v_idx) * HANGUL_T_COUNT;
            orig_end = vs + v.len_utf8();
            if let Some(&(ts, t)) = iter.peek()
                && is_t(t)
            {
                iter.next();
                s_val += (t as u32) - HANGUL_T_BASE;
                orig_end = ts + t.len_utf8();
            }
            if let Some(composed) = char::from_u32(s_val) {
                out_ch = composed;
            }
        } else if is_lv(ch)
            && let Some(&(ts, t)) = iter.peek()
            && is_t(t)
        {
            iter.next();
            let t_idx = (t as u32) - HANGUL_T_BASE;
            if let Some(composed) = char::from_u32((ch as u32) + t_idx) {
                out_ch = composed;
                orig_end = ts + t.len_utf8();
            }
        } else if ch.is_ascii_uppercase() {
            out_ch = ch.to_ascii_lowercase();
        }

        let norm_start = norm.len();
        norm.push(out_ch);
        char_spans.push((norm_start, orig_start, orig_end));
    }

    NormalizedText {
        norm,
        char_spans,
        orig_len: input.len(),
    }
}

fn clamp_char_boundary(s: &str, mut off: usize) -> usize {
    off = off.min(s.len());
    while off > 0 && !s.is_char_boundary(off) {
        off -= 1;
    }
    off
}

fn build_excerpt(text: &str, range: &Range<usize>) -> String {
    let start = clamp_char_boundary(text, range.start);
    let end = clamp_char_boundary(text, range.end);
    let before: String = text[..start]
        .chars()
        .rev()
        .take(18)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let matched = &text[start..end];
    let after: String = text[end..].chars().take(22).collect();
    format!("{before}{matched}{after}")
        .replace(['\r', '\n', '\u{FFFC}'], " ")
        .trim()
        .to_string()
}

/// Search one section in overlapping chunks with start-offset deduplication and cancellation.
/// Returns `None` if cancelled before completion.
pub fn search_section_chunked(
    section_id: &SectionId,
    section_index: usize,
    section_title: &str,
    text: &str,
    query: &str,
    chunk_bytes: usize,
    should_cancel: &impl Fn() -> bool,
) -> Option<Vec<SearchHit>> {
    let norm_query = normalize_with_map(query).norm;
    if norm_query.is_empty() || text.is_empty() {
        return Some(Vec::new());
    }

    let step = chunk_bytes.max(64);
    let overlap = (query.len().saturating_mul(4)).max(256);
    let mut seen_starts = HashSet::new();
    let mut hits = Vec::new();
    let mut pos = 0usize;

    while pos < text.len() {
        if should_cancel() {
            return None;
        }
        let end = clamp_char_boundary(text, pos.saturating_add(step).saturating_add(overlap));
        let slice = &text[pos..end];
        let normalized = normalize_with_map(slice);

        let mut search_from = 0usize;
        while let Some(rel) = normalized.norm[search_from..].find(&norm_query) {
            let m_start = search_from + rel;
            let m_end = m_start + norm_query.len();
            let local_orig = normalized.map_norm_range(m_start, m_end);
            let abs_start = pos + local_orig.start;
            let abs_end = pos + local_orig.end;
            if abs_end > abs_start && seen_starts.insert(abs_start) {
                let byte_range = abs_start..abs_end;
                hits.push(SearchHit {
                    section_id: section_id.clone(),
                    section_index,
                    section_title: section_title.to_string(),
                    excerpt: build_excerpt(text, &byte_range),
                    byte_range,
                });
            }
            // Advance by one normalized char to catch overlapping occurrences cleanly.
            let next_step = normalized.norm[m_start..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            search_from = m_start + next_step;
        }

        if end >= text.len() {
            break;
        }
        let next_pos = clamp_char_boundary(text, pos.saturating_add(step));
        if next_pos <= pos {
            let ch_len = text[pos..].chars().next().map(char::len_utf8).unwrap_or(1);
            pos = (pos + ch_len).min(text.len());
        } else {
            pos = next_pos;
        }
    }

    hits.sort_by_key(|h| h.byte_range.start);
    Some(hits)
}

/// Search multiple sections sequentially with shared cancellation check.
pub fn search_sections(
    sections: &[SearchSectionInput],
    query: &str,
    chunk_bytes: usize,
    should_cancel: &impl Fn() -> bool,
) -> Option<Vec<SearchHit>> {
    let mut all = Vec::new();
    for sec in sections {
        let mut part = search_section_chunked(
            &sec.section_id,
            sec.section_index,
            &sec.title,
            &sec.text,
            query,
            chunk_bytes,
            should_cancel,
        )?;
        all.append(&mut part);
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn t08_hangul_nfc_case_insensitive_and_reverse_mapping() {
        let nfd_gak = "\u{1100}\u{1161}\u{11A8}";
        let text = format!("시작 {nfd_gak} 그리고 Hello WORLD 끝");
        let hits = search_section_chunked(
            &SectionId::txt_main(),
            0,
            "본문",
            &text,
            "각",
            1024,
            &|| false,
        )
        .expect("not cancelled");
        assert_eq!(hits.len(), 1);
        assert_eq!(&text[hits[0].byte_range.clone()], nfd_gak);

        let en_hits = search_section_chunked(
            &SectionId::txt_main(),
            0,
            "본문",
            &text,
            "hello world",
            1024,
            &|| false,
        )
        .expect("not cancelled");
        assert_eq!(en_hits.len(), 1);
        assert_eq!(&text[en_hits[0].byte_range.clone()], "Hello WORLD");
    }

    #[test]
    fn t08_chunk_boundary_and_multi_section_search_without_duplicates() {
        // Place "별빛" right around 64-byte chunk boundary and in a second section.
        let sec0_text = format!(
            "{}별빛{}별빛{}",
            "가".repeat(20),
            "나".repeat(30),
            "다".repeat(5)
        );
        let sec1_text = "두 번째 장에서도 별빛이 반짝였다.".to_string();
        let inputs = vec![
            SearchSectionInput {
                section_id: SectionId::epub_spine(0, "ch1.xhtml"),
                section_index: 0,
                title: "1장".into(),
                text: sec0_text.clone(),
            },
            SearchSectionInput {
                section_id: SectionId::epub_spine(1, "ch2.xhtml"),
                section_index: 1,
                title: "2장".into(),
                text: sec1_text.clone(),
            },
        ];
        // Tiny chunk size forces overlap & boundary crossings.
        let hits = search_sections(&inputs, "별빛", 64, &|| false).expect("search ok");
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].section_index, 0);
        assert_eq!(hits[1].section_index, 0);
        assert_eq!(hits[2].section_index, 1);
        assert!(hits[0].byte_range.start < hits[1].byte_range.start);
        assert_eq!(&sec0_text[hits[0].byte_range.clone()], "별빛");
        assert_eq!(&sec0_text[hits[1].byte_range.clone()], "별빛");
        assert_eq!(&sec1_text[hits[2].byte_range.clone()], "별빛");
    }

    #[test]
    fn t08_search_cancellation_stops_early() {
        let big = "가나다라 ".repeat(200);
        let calls = AtomicUsize::new(0);
        let res = search_section_chunked(
            &SectionId::txt_main(),
            0,
            "긴 글",
            &big,
            "가나",
            64,
            &|| calls.fetch_add(1, Ordering::Relaxed) >= 2,
        );
        assert!(res.is_none());
    }
}
