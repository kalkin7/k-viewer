//! R06 TXT chapter heading detection and navigation helpers.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxtChapter {
    pub title: String,
    pub utf8_byte_offset: usize,
    pub is_fallback: bool,
}

fn strip_outer_brackets(s: &str) -> &str {
    let pairs = [('[', ']'), ('<', '>'), ('【', '】'), ('《', '》')];
    for (open, close) in pairs {
        if let Some(rest) = s.strip_prefix(open)
            && let Some(inner) = rest.strip_suffix(close)
        {
            return inner.trim();
        }
    }
    s
}

fn is_heading_boundary(rest: &str) -> bool {
    match rest.chars().next() {
        None => true,
        Some(c) => {
            c.is_whitespace()
                || matches!(
                    c,
                    ':' | '.'
                        | '-'
                        | '–'
                        | '—'
                        | '·'
                        | '/'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '<'
                        | '>'
                        | '「'
                        | '『'
                        | '《'
                        | '》'
                        | '【'
                        | '】'
                        | '~'
                        | '!'
                        | '?'
                )
        }
    }
}

fn is_keyword_tail_ok(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    match trimmed.chars().next() {
        None => true,
        Some(c) => matches!(
            c,
            ':' | '-'
                | '–'
                | '—'
                | '·'
                | '/'
                | '('
                | ')'
                | '['
                | ']'
                | '<'
                | '>'
                | '「'
                | '『'
                | '《'
                | '》'
                | '【'
                | '】'
                | '~'
        ),
    }
}

fn consume_ascii_digits(s: &str) -> Option<&str> {
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 { Some(&s[digits..]) } else { None }
}

fn consume_unit<'a>(s: &'a str, units: &[&str]) -> Option<&'a str> {
    for u in units {
        if let Some(rest) = s.strip_prefix(u) {
            return Some(rest);
        }
    }
    None
}

fn strip_ascii_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let len = prefix.len();
    let head = s.get(..len)?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&s[len..])
    } else {
        None
    }
}

fn matches_chapter_pattern(t: &str) -> bool {
    const FULL_UNITS: &[&str] = &["장", "화", "부", "편", "권", "막", "절", "회"];
    const SHORT_UNITS: &[&str] = &["화", "장", "부", "편", "권", "막", "회"];
    const KW_UNITS: &[&str] = &["화", "장", "편", "부"];
    const KR_KEYWORDS: &[&str] = &[
        "프롤로그",
        "에필로그",
        "외전",
        "막간",
        "서장",
        "종장",
        "머리말",
        "작가의 말",
        "후기",
    ];
    const EN_STANDALONE: &[&str] = &["prologue", "epilogue", "interlude"];
    const EN_NUMBERED: &[&str] = &["chapter", "episode", "part", "act"];

    // 1. 제 [ ] <digits> [ ] (장|화|부|편|권|막|절|회) <boundary>
    if let Some(rest) = t.strip_prefix('제')
        && let Some(after_digits) = consume_ascii_digits(rest.trim_start())
        && let Some(after_unit) = consume_unit(after_digits.trim_start(), FULL_UNITS)
        && is_heading_boundary(after_unit)
    {
        return true;
    }

    // 2. <digits> [ ] (화|장|부|편|권|막|회) <boundary>
    if let Some(after_digits) = consume_ascii_digits(t)
        && let Some(after_unit) = consume_unit(after_digits.trim_start(), SHORT_UNITS)
        && is_heading_boundary(after_unit)
    {
        return true;
    }

    // 3. Korean keywords: end/punctuation separator OR optional whitespace + digits (+ optional unit) + boundary
    for kw in KR_KEYWORDS {
        if let Some(after_kw) = t.strip_prefix(kw) {
            if is_keyword_tail_ok(after_kw) {
                return true;
            }
            if let Some(after_digits) = consume_ascii_digits(after_kw.trim_start()) {
                if is_heading_boundary(after_digits) {
                    return true;
                }
                if let Some(after_unit) = consume_unit(after_digits.trim_start(), KW_UNITS)
                    && is_heading_boundary(after_unit)
                {
                    return true;
                }
            }
        }
    }

    // 4. English keywords (case-insensitive)
    for kw in EN_STANDALONE {
        if let Some(after_kw) = strip_ascii_prefix_ignore_case(t, kw) {
            if is_keyword_tail_ok(after_kw) {
                return true;
            }
            if after_kw.starts_with(|c: char| c.is_whitespace())
                && let Some(after_digits) = consume_ascii_digits(after_kw.trim_start())
                && is_heading_boundary(after_digits)
            {
                return true;
            }
        }
    }
    for kw in EN_NUMBERED {
        if let Some(after_kw) = strip_ascii_prefix_ignore_case(t, kw)
            && after_kw.starts_with(|c: char| c.is_whitespace() || c == '.')
        {
            let trimmed = after_kw
                .trim_start()
                .strip_prefix('.')
                .unwrap_or(after_kw)
                .trim_start();
            if let Some(after_digits) = consume_ascii_digits(trimmed)
                && is_heading_boundary(after_digits)
            {
                return true;
            }
        }
    }

    false
}

/// Returns true when `line` matches a standalone TXT chapter heading (R06).
pub fn is_txt_chapter_heading(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.chars().count() > 80 {
        return false;
    }
    if t.chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c.is_whitespace())
    {
        return false;
    }
    let core = strip_outer_brackets(t);
    if core.is_empty() {
        return false;
    }
    matches_chapter_pattern(core)
}

/// Scan normalized LF text line-by-line and extract TXT chapter headings with exact UTF-8 offsets.
pub fn detect_txt_chapters(base_text: &str) -> Vec<TxtChapter> {
    let mut chapters = Vec::new();
    let mut line_start = 0usize;
    let bytes = base_text.as_bytes();
    while line_start < bytes.len() {
        let rest = &base_text[line_start..];
        let (line, next_start) = match rest.find('\n') {
            Some(rel) => (&rest[..rel], line_start + rel + 1),
            None => (rest, bytes.len()),
        };
        if is_txt_chapter_heading(line) {
            chapters.push(TxtChapter {
                title: line.trim().to_string(),
                utf8_byte_offset: line_start,
                is_fallback: false,
            });
        }
        line_start = next_start;
    }
    chapters
}

/// Return TOC entries for TXT: detected chapters, or a single `'처음으로'` fallback item.
pub fn txt_toc_entries(chapters: &[TxtChapter]) -> Vec<TxtChapter> {
    if chapters.is_empty() {
        vec![TxtChapter {
            title: "처음으로".to_string(),
            utf8_byte_offset: 0,
            is_fallback: true,
        }]
    } else {
        chapters.to_vec()
    }
}

pub fn current_txt_chapter_index(chapters: &[TxtChapter], orig_offset: usize) -> Option<usize> {
    chapters
        .iter()
        .rposition(|ch| ch.utf8_byte_offset <= orig_offset)
}

pub fn next_txt_chapter_offset(chapters: &[TxtChapter], orig_offset: usize) -> Option<usize> {
    match current_txt_chapter_index(chapters, orig_offset) {
        None => chapters.first().map(|c| c.utf8_byte_offset),
        Some(i) => chapters.get(i + 1).map(|c| c.utf8_byte_offset),
    }
}

pub fn prev_txt_chapter_offset(chapters: &[TxtChapter], orig_offset: usize) -> Option<usize> {
    match current_txt_chapter_index(chapters, orig_offset) {
        Some(i) if i > 0 => Some(chapters[i - 1].utf8_byte_offset),
        Some(0) if orig_offset > chapters[0].utf8_byte_offset => Some(chapters[0].utf8_byte_offset),
        _ if orig_offset > 0 => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t12_detects_exact_six_positive_and_rejects_negatives() {
        let too_long = format!("제99화 {}", "가".repeat(80));
        let lines = [
            "프롤로그",
            "첫 문장입니다.",
            "그는 3화를 읽었다.",
            "제 1장",
            "0042",
            "3화를 읽고 잤다.",
            "프롤로그는 길었다.",
            "003화",
            "본문 계속.",
            "제12화 귀환",
            &too_long,
            "외전 2",
            "외전 본문.",
            "에필로그",
        ];
        let text = lines.join("\n");
        let chapters = detect_txt_chapters(&text);
        let titles: Vec<_> = chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "프롤로그",
                "제 1장",
                "003화",
                "제12화 귀환",
                "외전 2",
                "에필로그",
            ]
        );

        // Verify each byte offset lands on the exact heading line.
        for ch in &chapters {
            assert!(
                text[ch.utf8_byte_offset..].starts_with(&ch.title),
                "offset {} did not match {}",
                ch.utf8_byte_offset,
                ch.title
            );
        }

        // Verify next/prev chapter navigation.
        assert_eq!(current_txt_chapter_index(&chapters, 0), Some(0));
        let off1 = next_txt_chapter_offset(&chapters, 0).expect("next 1");
        assert_eq!(off1, chapters[1].utf8_byte_offset);
        assert_eq!(
            next_txt_chapter_offset(&chapters, chapters[5].utf8_byte_offset),
            None
        );
        assert_eq!(
            prev_txt_chapter_offset(&chapters, chapters[2].utf8_byte_offset),
            Some(chapters[1].utf8_byte_offset)
        );
        assert_eq!(
            prev_txt_chapter_offset(&chapters, chapters[1].utf8_byte_offset + 5),
            Some(chapters[0].utf8_byte_offset)
        );
        assert_eq!(
            prev_txt_chapter_offset(&chapters, chapters[0].utf8_byte_offset + 5),
            Some(chapters[0].utf8_byte_offset)
        );
    }

    #[test]
    fn t12_zero_matches_returns_home_fallback_only() {
        let text = "평범한 소설 문장만 계속 이어집니다.\n두 번째 문단입니다.";
        let chapters = detect_txt_chapters(text);
        assert!(chapters.is_empty());
        let toc = txt_toc_entries(&chapters);
        assert_eq!(toc.len(), 1);
        assert_eq!(toc[0].title, "처음으로");
        assert_eq!(toc[0].utf8_byte_offset, 0);
        assert!(toc[0].is_fallback);
    }

    #[test]
    fn supports_bracketed_and_english_chapter_headings() {
        assert!(is_txt_chapter_heading("[제3화 약속]"));
        assert!(is_txt_chapter_heading("《Chapter 12: Dawn》"));
        assert!(is_txt_chapter_heading("Prologue"));
        assert!(is_txt_chapter_heading("epilogue 2"));
        assert!(!is_txt_chapter_heading("[평범한 괄호 문장]"));
        assert!(!is_txt_chapter_heading(""));
        assert!(!is_txt_chapter_heading("12345"));
    }
}
