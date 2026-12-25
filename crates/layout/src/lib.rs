//! Deterministic paragraph layout, tracking (`letter_px`), justification (R02c), and hit-mapping.

use reader_core::{TextAlignment, WrapPolicy};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Text measurement interface injected by tests (fixed mock) or Windows/GPUI (`WindowTextSystem`).
pub trait TextMeasurer {
    fn measure_text(&mut self, text: &str) -> f32;
    fn space_width(&mut self) -> f32;
    fn em_width(&mut self) -> f32;
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutParams {
    pub column_width: f32,
    pub line_height: f32,
    pub letter_px: f32,
    pub paragraph_gap_px: f32,
    pub indent_px: f32,
    pub alignment: TextAlignment,
    pub wrap: WrapPolicy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionedSegment {
    pub text: String,
    pub byte_range: Range<usize>,
    pub x: f32,
    pub width: f32,
    pub is_space: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutLine {
    pub y: f32,
    pub height: f32,
    pub byte_range: Range<usize>,
    pub content_width: f32,
    pub justified: bool,
    pub is_paragraph_end: bool,
    pub segments: Vec<PositionedSegment>,
}

impl LaidOutLine {
    /// Rightmost pixel edge of non-whitespace content in this line.
    pub fn right_edge(&self) -> f32 {
        self.segments
            .iter()
            .rev()
            .find(|s| !s.is_space)
            .map(|s| s.x + s.width)
            .unwrap_or(0.0)
    }
}

/// Maps screen coordinates back to source UTF-8 byte offsets.
#[derive(Debug, Clone, Default)]
pub struct HitMap {
    pub lines: Vec<LaidOutLine>,
}

impl HitMap {
    pub fn byte_offset_at(&self, x: f32, y: f32) -> Option<usize> {
        let line = self.lines.iter().find(|l| y >= l.y && y < l.y + l.height)?;
        if line.segments.is_empty() {
            return Some(line.byte_range.start);
        }
        for seg in &line.segments {
            if x <= seg.x {
                return Some(seg.byte_range.start);
            }
            if x < seg.x + seg.width {
                let ratio = ((x - seg.x) / seg.width.max(0.001)).clamp(0.0, 1.0);
                let g_count = seg.text.graphemes(true).count().max(1);
                let g_idx = (ratio * g_count as f32).floor() as usize;
                let byte_delta = seg
                    .text
                    .grapheme_indices(true)
                    .nth(g_idx)
                    .map(|(i, _)| i)
                    .unwrap_or(seg.text.len());
                return Some(seg.byte_range.start + byte_delta);
            }
        }
        Some(line.byte_range.end)
    }
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    byte_range: Range<usize>,
    width: f32,
    is_space: bool,
}

fn measure_with_tracking(text: &str, letter_px: f32, measurer: &mut impl TextMeasurer) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    if letter_px.abs() < f32::EPSILON {
        return measurer.measure_text(text);
    }
    let mut total = 0.0;
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    for (i, g) in graphemes.iter().enumerate() {
        total += measurer.measure_text(g);
        if i + 1 < graphemes.len() {
            total += letter_px;
        }
    }
    total.max(0.0)
}

fn is_closing_punct(g: &str) -> bool {
    matches!(
        g,
        "." | "," | "!" | "?" | ";" | ":" | ")" | "]" | "}" | "”" | "’" | "」" | "』" | "。" | "，"
    )
}

fn tokenize_paragraph(
    para: &str,
    base_offset: usize,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> Vec<Token> {
    let mut tokens = Vec::new();
    match params.wrap {
        WrapPolicy::Grapheme => {
            for (rel, g) in para.grapheme_indices(true) {
                let is_space = g.chars().all(char::is_whitespace);
                let width = if is_space {
                    measurer.space_width()
                } else {
                    measure_with_tracking(g, params.letter_px, measurer)
                };
                tokens.push(Token {
                    text: g.to_string(),
                    byte_range: (base_offset + rel)..(base_offset + rel + g.len()),
                    width,
                    is_space,
                });
            }
        }
        WrapPolicy::Word => {
            let mut cursor = 0;
            while cursor < para.len() {
                let ch = para[cursor..].chars().next().expect("non-empty");
                let is_ws = ch.is_whitespace();
                let mut end = cursor + ch.len_utf8();
                while end < para.len() {
                    let next = para[end..].chars().next().expect("non-empty");
                    if next.is_whitespace() != is_ws {
                        break;
                    }
                    end += next.len_utf8();
                }
                let slice = &para[cursor..end];
                let width = if is_ws {
                    slice.chars().count().max(1) as f32 * measurer.space_width()
                } else {
                    measure_with_tracking(slice, params.letter_px, measurer)
                };
                tokens.push(Token {
                    text: slice.to_string(),
                    byte_range: (base_offset + cursor)..(base_offset + end),
                    width,
                    is_space: is_ws,
                });
                cursor = end;
            }
        }
    }
    tokens
}

fn split_overlong_token(
    token: Token,
    max_width: f32,
    letter_px: f32,
    measurer: &mut impl TextMeasurer,
) -> Vec<Token> {
    if token.is_space || token.width <= max_width {
        return vec![token];
    }
    let mut parts = Vec::new();
    let mut chunk = String::new();
    let mut chunk_start = token.byte_range.start;
    let mut chunk_w = 0.0;

    for (rel, g) in token.text.grapheme_indices(true) {
        let gw = measurer.measure_text(g);
        let extra = if chunk.is_empty() { 0.0 } else { letter_px };
        if !chunk.is_empty() && chunk_w + extra + gw > max_width {
            let end = token.byte_range.start + rel;
            parts.push(Token {
                text: std::mem::take(&mut chunk),
                byte_range: chunk_start..end,
                width: chunk_w.max(0.0),
                is_space: false,
            });
            chunk_start = end;
            chunk_w = 0.0;
        }
        if !chunk.is_empty() {
            chunk_w += letter_px;
        }
        chunk.push_str(g);
        chunk_w += gw;
    }

    if !chunk.is_empty() {
        parts.push(Token {
            text: chunk,
            byte_range: chunk_start..token.byte_range.end,
            width: chunk_w.max(0.0),
            is_space: false,
        });
    }
    parts
}

struct LineBox {
    start_x: f32,
    y: f32,
    height: f32,
    target_right: f32,
    is_paragraph_end: bool,
    em_width: f32,
}

fn build_line(mut tokens: Vec<Token>, box_spec: LineBox, params: &LayoutParams) -> LaidOutLine {
    let LineBox {
        start_x,
        y,
        height,
        target_right,
        is_paragraph_end,
        em_width,
    } = box_spec;
    // Drop trailing spaces for visual edge calculation while preserving byte range.
    let byte_start = tokens.first().map(|t| t.byte_range.start).unwrap_or(0);
    let byte_end = tokens
        .last()
        .map(|t| t.byte_range.end)
        .unwrap_or(byte_start);
    while tokens.last().is_some_and(|t| t.is_space) {
        tokens.pop();
    }

    let gap_between_tokens = if params.letter_px.abs() < f32::EPSILON {
        0.0
    } else {
        params.letter_px
    };

    let mut raw_width = 0.0;
    let mut space_count = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        if i > 0 && !tok.is_space && !tokens[i - 1].is_space {
            raw_width += gap_between_tokens;
        }
        raw_width += tok.width;
        if tok.is_space {
            space_count += 1;
        }
    }

    let avail = (target_right - start_x).max(0.0);
    let extra_space_each = if params.alignment == TextAlignment::Justify
        && !is_paragraph_end
        && space_count > 0
        && raw_width < avail
    {
        let leftover = avail - raw_width;
        (leftover / space_count as f32).min(0.5 * em_width)
    } else {
        0.0
    };
    let justified = extra_space_each > 0.0;

    let mut x = start_x;
    let mut segments = Vec::with_capacity(tokens.len());
    for (i, tok) in tokens.into_iter().enumerate() {
        if i > 0
            && !tok.is_space
            && !segments
                .last()
                .is_some_and(|s: &PositionedSegment| s.is_space)
        {
            x += gap_between_tokens;
        }
        let width = if tok.is_space {
            tok.width + extra_space_each
        } else {
            tok.width
        };
        segments.push(PositionedSegment {
            text: tok.text,
            byte_range: tok.byte_range,
            x,
            width,
            is_space: tok.is_space,
        });
        x += width;
    }

    let content_width = (x - start_x).max(0.0);
    LaidOutLine {
        y,
        height,
        byte_range: byte_start..byte_end,
        content_width,
        justified,
        is_paragraph_end,
        segments,
    }
}

/// Lay out normalized text (LF paragraph breaks) into positioned lines and segments.
pub fn layout_text(
    text: &str,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> Vec<LaidOutLine> {
    if params.column_width <= 0.0 || text.is_empty() {
        return Vec::new();
    }
    let em_width = measurer.em_width().max(1.0);
    let max_width = params.column_width;
    let mut lines = Vec::new();
    let mut y = 0.0;
    let mut offset = 0usize;

    for raw_para in text.split('\n') {
        let para_start = offset;
        offset += raw_para.len() + 1; // +1 for LF

        if raw_para.is_empty() {
            lines.push(LaidOutLine {
                y,
                height: params.line_height,
                byte_range: para_start..para_start,
                content_width: 0.0,
                justified: false,
                is_paragraph_end: true,
                segments: Vec::new(),
            });
            y += params.line_height + params.paragraph_gap_px;
            continue;
        }

        let tokens = tokenize_paragraph(raw_para, para_start, params, measurer);
        let mut line_tokens: Vec<Token> = Vec::new();
        let mut line_w = 0.0;
        let mut is_first_line = true;

        let mut i = 0;
        while i < tokens.len() {
            let tok = tokens[i].clone();
            let line_start_x = if is_first_line { params.indent_px } else { 0.0 };
            let line_avail = (max_width - line_start_x).max(1.0);

            if line_tokens.is_empty() && tok.is_space {
                // Skip leading spaces on wrapped continuation lines only.
                if !is_first_line {
                    i += 1;
                    continue;
                }
            }

            let inter = if !line_tokens.is_empty()
                && !tok.is_space
                && !line_tokens.last().is_some_and(|t| t.is_space)
                && params.letter_px.abs() >= f32::EPSILON
            {
                params.letter_px
            } else {
                0.0
            };

            if !line_tokens.is_empty() && line_w + inter + tok.width > line_avail {
                // Simple hanging rule: avoid starting a wrapped line with closing punctuation.
                if tok
                    .text
                    .graphemes(true)
                    .next()
                    .is_some_and(is_closing_punct)
                    && line_w + inter + tok.width <= line_avail + em_width * 0.6
                {
                    line_w += inter + tok.width;
                    line_tokens.push(tok);
                    i += 1;
                    continue;
                }
                lines.push(build_line(
                    std::mem::take(&mut line_tokens),
                    LineBox {
                        start_x: line_start_x,
                        y,
                        height: params.line_height,
                        target_right: max_width,
                        is_paragraph_end: false,
                        em_width,
                    },
                    params,
                ));
                y += params.line_height;
                line_w = 0.0;
                is_first_line = false;
                continue;
            }

            if line_tokens.is_empty() && tok.width > line_avail && !tok.is_space {
                let parts = split_overlong_token(tok, line_avail, params.letter_px, measurer);
                let mut part_iter = parts.into_iter().peekable();
                while let Some(part) = part_iter.next() {
                    if part_iter.peek().is_some() {
                        lines.push(build_line(
                            vec![part],
                            LineBox {
                                start_x: line_start_x,
                                y,
                                height: params.line_height,
                                target_right: max_width,
                                is_paragraph_end: false,
                                em_width,
                            },
                            params,
                        ));
                        y += params.line_height;
                        is_first_line = false;
                    } else {
                        line_w = part.width;
                        line_tokens.push(part);
                    }
                }
                i += 1;
                continue;
            }

            line_w += inter + tok.width;
            line_tokens.push(tok);
            i += 1;
        }

        if !line_tokens.is_empty() {
            let line_start_x = if is_first_line { params.indent_px } else { 0.0 };
            lines.push(build_line(
                line_tokens,
                LineBox {
                    start_x: line_start_x,
                    y,
                    height: params.line_height,
                    target_right: max_width,
                    is_paragraph_end: true,
                    em_width,
                },
                params,
            ));
            y += params.line_height + params.paragraph_gap_px;
        }
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMeasurer {
        char_w: f32,
        space_w: f32,
        em_w: f32,
    }

    impl TextMeasurer for MockMeasurer {
        fn measure_text(&mut self, text: &str) -> f32 {
            text.graphemes(true)
                .map(|g| {
                    if g.chars().all(char::is_whitespace) {
                        self.space_w
                    } else if g.is_ascii() {
                        self.char_w * 0.55
                    } else {
                        self.char_w
                    }
                })
                .sum()
        }

        fn space_width(&mut self) -> f32 {
            self.space_w
        }

        fn em_width(&mut self) -> f32 {
            self.em_w
        }
    }

    #[test]
    fn justify_aligns_non_final_line_within_1px_and_keeps_final_line_left() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 240.0,
            line_height: 34.0,
            letter_px: 0.0,
            paragraph_gap_px: 8.0,
            indent_px: 0.0,
            alignment: TextAlignment::Justify,
            wrap: WrapPolicy::Word,
        };
        let text = "가나 다라 마바 사아 자차 카타 파하";
        let lines = layout_text(text, &params, &mut m);
        assert!(lines.len() >= 2);
        let first = &lines[0];
        let last = lines.last().expect("last line");
        assert!(first.justified);
        assert!(
            (first.right_edge() - params.column_width).abs() <= 1.0,
            "right_edge={} col={}",
            first.right_edge(),
            params.column_width
        );
        assert!(!last.justified);
    }

    #[test]
    fn justify_caps_extra_space_at_half_em() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 200.0,
            line_height: 34.0,
            letter_px: 0.0,
            paragraph_gap_px: 8.0,
            indent_px: 0.0,
            alignment: TextAlignment::Justify,
            wrap: WrapPolicy::Word,
        };
        let text = "가나 아주긴한글어절입니다다음줄로넘어갑니다";
        let lines = layout_text(text, &params, &mut m);
        assert!(lines.len() >= 2);
        let first = &lines[0];
        if let Some(sp) = first.segments.iter().find(|s| s.is_space) {
            assert!(sp.width <= m.space_width() + 0.5 * m.em_width() + 0.01);
        }
    }

    #[test]
    fn letter_spacing_increases_line_width() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let base = LayoutParams {
            column_width: 600.0,
            line_height: 34.0,
            letter_px: 0.0,
            paragraph_gap_px: 0.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let wide = LayoutParams {
            letter_px: 3.0,
            ..base.clone()
        };
        let l0 = layout_text("가나다라", &base, &mut m);
        let l1 = layout_text("가나다라", &wide, &mut m);
        assert!((l1[0].content_width - (l0[0].content_width + 9.0)).abs() < 0.01);
    }

    #[test]
    fn overlong_url_and_family_emoji_split_on_grapheme_boundaries() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 120.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 0.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let text = "https://example.com/abcdefghijklmnopqrstuvwxyz 👨‍👩‍👧‍👦";
        let lines = layout_text(text, &params, &mut m);
        assert!(lines.len() >= 3);
        for line in &lines {
            for seg in &line.segments {
                assert!(text.is_char_boundary(seg.byte_range.start));
                assert!(text.is_char_boundary(seg.byte_range.end));
                assert_eq!(&text[seg.byte_range.clone()], seg.text);
            }
        }
    }

    #[test]
    fn hitmap_returns_valid_utf8_offset() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 400.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 0.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let text = "가나다라마바사";
        let lines = layout_text(text, &params, &mut m);
        let hitmap = HitMap { lines };
        let offset = hitmap.byte_offset_at(45.0, 10.0).expect("hit");
        assert!(text.is_char_boundary(offset));
        assert_eq!(offset, 6); // '다'
    }
}
