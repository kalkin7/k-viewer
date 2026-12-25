//! R03-3 TXT display cleanup (collapse blank lines & join wrapped lines) with exact
//! bidirectional UTF-8 offset mapping so anchors, bookmarks, and search stay source-stable.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSpanMap {
    pub display_range: Range<usize>,
    pub orig_range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanedTextView {
    pub display_text: String,
    pub spans: Vec<TextSpanMap>,
    pub orig_len: usize,
}

impl CleanedTextView {
    pub fn identity(base_text: &str) -> Self {
        let len = base_text.len();
        let spans = if len == 0 {
            Vec::new()
        } else {
            vec![TextSpanMap {
                display_range: 0..len,
                orig_range: 0..len,
            }]
        };
        Self {
            display_text: base_text.to_string(),
            spans,
            orig_len: len,
        }
    }

    fn clamp_display(&self, off: usize) -> usize {
        let mut o = off.min(self.display_text.len());
        while o > 0 && !self.display_text.is_char_boundary(o) {
            o -= 1;
        }
        o
    }

    /// Map a display UTF-8 byte offset back to the original base UTF-8 byte offset.
    pub fn display_to_orig(&self, display_offset: usize) -> usize {
        if self.spans.is_empty() {
            return 0;
        }
        let off = self.clamp_display(display_offset);
        for sp in &self.spans {
            if off >= sp.display_range.start && off < sp.display_range.end {
                let d_len = sp.display_range.end - sp.display_range.start;
                let o_len = sp.orig_range.end - sp.orig_range.start;
                if d_len == o_len {
                    return sp.orig_range.start + (off - sp.display_range.start);
                }
                return sp.orig_range.start;
            }
        }
        // At exact end of display_text, map to the end of the final span.
        self.spans
            .last()
            .map(|s| s.orig_range.end)
            .unwrap_or(self.orig_len)
    }

    /// Map an original base UTF-8 byte offset to display UTF-8 byte offset.
    /// Hidden offsets snap forward to the next visible character (or end if at EOF).
    pub fn orig_to_display(&self, orig_offset: usize) -> usize {
        if self.spans.is_empty() {
            return 0;
        }
        let off = orig_offset.min(self.orig_len);
        for sp in &self.spans {
            if off >= sp.orig_range.start && off < sp.orig_range.end {
                let d_len = sp.display_range.end - sp.display_range.start;
                let o_len = sp.orig_range.end - sp.orig_range.start;
                let mapped = if d_len == o_len {
                    sp.display_range.start + (off - sp.orig_range.start)
                } else {
                    sp.display_range.start
                };
                return self.clamp_display(mapped);
            }
            if off < sp.orig_range.start {
                return self.clamp_display(sp.display_range.start);
            }
        }
        self.display_text.len()
    }

    pub fn display_range_to_orig(&self, range: Range<usize>) -> Range<usize> {
        let a = self.display_to_orig(range.start.min(range.end));
        let b = self.display_to_orig(range.start.max(range.end));
        a..b.max(a)
    }

    pub fn orig_range_to_display(&self, range: Range<usize>) -> Range<usize> {
        let a = self.orig_to_display(range.start.min(range.end));
        let b = self.orig_to_display(range.start.max(range.end));
        a..b.max(a)
    }
}

struct LineSlice<'a> {
    text: &'a str,
    orig_start: usize,
    orig_end: usize,
    has_lf: bool,
}

fn is_divider_line(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 2 {
        return false;
    }
    t.chars().all(|c| {
        matches!(
            c,
            '-' | '─' | '=' | '*' | '~' | '•' | '·' | '■' | '◆' | '※' | ' '
        )
    }) && t.chars().any(|c| c != ' ')
}

fn is_chapter_heading_line(line: &str, _preceded_by_blank: bool) -> bool {
    let t = line.trim();
    if t.is_empty() || t.chars().count() > 80 {
        return false;
    }
    for kw in ["프롤로그", "에필로그", "외전", "막간", "작가의 말"] {
        if t.starts_with(kw) {
            return true;
        }
    }
    if let Some(rest) = t.strip_prefix('제') {
        let r = rest.trim_start();
        let digits = r.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            let after = r[digits..].trim_start();
            if after.starts_with('장')
                || after.starts_with('화')
                || after.starts_with('부')
                || after.starts_with('편')
                || after.starts_with('권')
            {
                return true;
            }
        }
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let after = t[digits..].trim_start();
        if after.starts_with('화') || after.starts_with('장') {
            return true;
        }
    }
    (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('<') && t.ends_with('>'))
}

fn starts_indented(line: &str) -> bool {
    line.starts_with([' ', '\t', '\u{3000}'])
}

fn starts_dialogue(line: &str) -> bool {
    line.trim_start().starts_with([
        '"', '\'', '“', '‘', '「', '『', '[', '(', '-', '—', '–', '•', '·',
    ])
}

fn ends_sentence(line: &str) -> bool {
    let t = line.trim_end();
    t.ends_with([
        '.', '!', '?', '…', '⋯', '~', '"', '\'', '”', '’', '」', '』', ')', ']', ':', ';', '。',
        '！', '？',
    ])
}

/// Build a non-destructive cleaned display view of normalized LF text (R03-3).
pub fn build_cleaned_text(
    base_text: &str,
    collapse_blank_lines: bool,
    join_wrapped_lines: bool,
) -> CleanedTextView {
    if !collapse_blank_lines && !join_wrapped_lines {
        return CleanedTextView::identity(base_text);
    }
    if base_text.is_empty() {
        return CleanedTextView::identity("");
    }

    let mut lines = Vec::new();
    let mut cursor = 0usize;
    while cursor <= base_text.len() {
        let rest = &base_text[cursor..];
        match rest.find('\n') {
            Some(rel) => {
                lines.push(LineSlice {
                    text: &rest[..rel],
                    orig_start: cursor,
                    orig_end: cursor + rel,
                    has_lf: true,
                });
                cursor += rel + 1;
                if cursor == base_text.len() {
                    break;
                }
            }
            None => {
                if !rest.is_empty() {
                    lines.push(LineSlice {
                        text: rest,
                        orig_start: cursor,
                        orig_end: base_text.len(),
                        has_lf: false,
                    });
                }
                break;
            }
        }
    }

    let mut display_text = String::with_capacity(base_text.len());
    let mut spans = Vec::with_capacity(lines.len() * 2);
    let mut prev_blank = true;

    for i in 0..lines.len() {
        let cur = &lines[i];
        let cur_blank = cur.text.trim().is_empty();

        if collapse_blank_lines && cur_blank && prev_blank && i > 0 {
            continue;
        }

        if !cur.text.is_empty() {
            let ds = display_text.len();
            display_text.push_str(cur.text);
            let de = display_text.len();
            spans.push(TextSpanMap {
                display_range: ds..de,
                orig_range: cur.orig_start..cur.orig_end,
            });
        }

        if cur.has_lf && i + 1 < lines.len() {
            let next = &lines[i + 1];
            let next_blank = next.text.trim().is_empty();
            let should_join = join_wrapped_lines
                && !cur_blank
                && !next_blank
                && !is_divider_line(cur.text)
                && !is_divider_line(next.text)
                && !is_chapter_heading_line(cur.text, prev_blank)
                && !is_chapter_heading_line(next.text, cur_blank)
                && !starts_indented(next.text)
                && !starts_dialogue(next.text)
                && !ends_sentence(cur.text);

            let ds = display_text.len();
            display_text.push(if should_join { ' ' } else { '\n' });
            let de = display_text.len();
            spans.push(TextSpanMap {
                display_range: ds..de,
                orig_range: cur.orig_end..(cur.orig_end + 1),
            });
        }

        prev_blank = cur_blank;
    }

    CleanedTextView {
        display_text,
        spans,
        orig_len: base_text.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r03_collapse_blank_lines_and_join_wrapped_lines_protects_structure() {
        let raw = "제1화 시작\n\n\n\n그는 어두운\n골목을 천천히 걸었다.\n“거기 누구야?”\n---\n  들여쓰기 줄";
        let view = build_cleaned_text(raw, true, true);
        let expected =
            "제1화 시작\n\n그는 어두운 골목을 천천히 걸었다.\n“거기 누구야?”\n---\n  들여쓰기 줄";
        assert_eq!(view.display_text, expected);
    }

    #[test]
    fn r03_cleanup_bidirectional_offset_mapping_preserves_anchor() {
        let raw = "첫째 문장\n\n\n\n둘째 문장의\n이어지는 부분.";
        let view = build_cleaned_text(raw, true, true);
        let orig_pos = raw.find("둘째").expect("둘째");
        let disp_pos = view.orig_to_display(orig_pos);
        assert!(view.display_text[disp_pos..].starts_with("둘째"));
        assert_eq!(view.display_to_orig(disp_pos), orig_pos);

        // Offset inside collapsed blank lines snaps forward to "둘째".
        let hidden_off = raw.find("\n\n\n").expect("blank") + 2;
        let snapped = view.orig_to_display(hidden_off);
        assert!(view.display_text[snapped..].starts_with("둘째"));
    }
}
