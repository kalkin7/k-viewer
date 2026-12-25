//! Deterministic paragraph layout, viewport-first single-page pagination (R02),
//! tracking (`letter_px`), justification (R02c), and hit-mapping.

use reader_core::{BlockAlignHint, BlockKind, RichSection, TextAlignment, WrapPolicy};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Resolved inline styling attached to a positioned text segment (R04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub code: bool,
    pub superscript: bool,
    pub is_heading: bool,
    pub is_muted: bool,
    pub link_index: Option<usize>,
}

/// Positioned illustration (or missing/blocked fallback placeholder) inside a laid-out page.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutImage {
    pub image_index: usize,
    pub x: f32,
    pub width: f32,
    pub height: f32,
    pub fallback_text: Option<String>,
}

/// Image metric lookup result used by rich EPUB layout without decoding pixels inside `layout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSizeInfo {
    Dimensions(u32, u32),
    Fallback(String),
}

pub trait ImageMetricsProvider {
    fn image_info(&mut self, image_index: usize) -> ImageSizeInfo;
}

/// Text measurement interface injected by tests (fixed mock) or Windows/GPUI (`WindowTextSystem`).
pub trait TextMeasurer {
    fn measure_text(&mut self, text: &str) -> f32;
    fn space_width(&mut self) -> f32;
    fn em_width(&mut self) -> f32;
    fn measure_styled(&mut self, text: &str, _style: InlineStyle, font_scale: f32) -> f32 {
        self.measure_text(text) * font_scale
    }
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
    pub style: InlineStyle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutLine {
    pub y: f32,
    pub height: f32,
    pub byte_range: Range<usize>,
    pub content_width: f32,
    pub justified: bool,
    pub is_paragraph_end: bool,
    pub font_scale: f32,
    pub image: Option<LaidOutImage>,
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

/// One laid-out single page covering `[start_offset, end_offset)` in the base UTF-8 string.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSlice {
    pub start_offset: usize,
    pub end_offset: usize,
    pub lines: Vec<LaidOutLine>,
    pub reached_eof: bool,
}

/// Tracks confirmed page start offsets for fast backward navigation without full-book indexing.
#[derive(Debug, Clone, Default)]
pub struct PageHistory {
    starts: Vec<usize>,
    current_idx: usize,
}

impl PageHistory {
    pub fn new() -> Self {
        Self {
            starts: vec![0],
            current_idx: 0,
        }
    }

    pub fn current_start(&self) -> usize {
        self.starts.get(self.current_idx).copied().unwrap_or(0)
    }

    /// 1-indexed page number.
    pub fn current_page_number(&self) -> usize {
        self.current_idx + 1
    }

    pub fn advance_to(&mut self, next_offset: usize) {
        if self.current_idx + 1 < self.starts.len() {
            if self.starts[self.current_idx + 1] == next_offset {
                self.current_idx += 1;
                return;
            }
            self.starts.truncate(self.current_idx + 1);
        }
        if next_offset > self.current_start() {
            self.starts.push(next_offset);
            self.current_idx += 1;
        }
    }

    pub fn go_prev(&mut self) -> Option<usize> {
        if self.current_idx == 0 {
            return None;
        }
        self.current_idx -= 1;
        Some(self.starts[self.current_idx])
    }

    pub fn go_home(&mut self) -> usize {
        self.starts.clear();
        self.starts.push(0);
        self.current_idx = 0;
        0
    }

    /// Preserve reading anchor across resize / font change by resetting history at `offset`.
    pub fn reset_to_offset(&mut self, offset: usize) {
        self.starts.clear();
        self.starts.push(offset);
        self.current_idx = 0;
    }

    /// Compute reading progress percentage per R02 (0% for empty, 100% at EOF).
    pub fn progress_percent(total_bytes: usize, end_offset: usize, reached_eof: bool) -> f64 {
        if total_bytes == 0 {
            return 0.0;
        }
        if reached_eof || end_offset >= total_bytes {
            return 100.0;
        }
        ((end_offset as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0)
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

    /// Return the link index under `(x, y)` in column-local coordinates, if any.
    pub fn link_at(&self, x: f32, y: f32) -> Option<usize> {
        let line = self.lines.iter().find(|l| y >= l.y && y < l.y + l.height)?;
        for seg in &line.segments {
            if seg.style.link_index.is_some() && x >= seg.x && x <= seg.x + seg.width {
                return seg.style.link_index;
            }
        }
        None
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
            style: InlineStyle::default(),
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
        font_scale: 1.0,
        image: None,
        segments,
    }
}

struct ParagraphCtx {
    para_start: usize,
    is_para_start: bool,
    start_y: f32,
    max_y: Option<f32>,
    allow_overflow_first: bool,
    em_width: f32,
}

/// Lay out a single paragraph slice `[para_start, para_start + para.len())`,
/// yielding lines until complete or `max_y` would be exceeded (always emitting at least one line
/// when `allow_overflow_first` is true).
fn layout_paragraph_limited(
    para: &str,
    ctx: ParagraphCtx,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
    out_lines: &mut Vec<LaidOutLine>,
) -> (f32, usize, bool) {
    let ParagraphCtx {
        para_start,
        is_para_start,
        start_y,
        max_y,
        allow_overflow_first,
        em_width,
    } = ctx;
    let mut y = start_y;
    let max_width = params.column_width;
    let tokens = tokenize_paragraph(para, para_start, params, measurer);
    let mut line_tokens: Vec<Token> = Vec::new();
    let mut line_w = 0.0;
    let mut is_first_line = is_para_start;
    let mut emitted_any = false;
    let mut consumed_end = para_start;

    let try_push = |tokens: Vec<Token>,
                    line_start_x: f32,
                    is_para_end: bool,
                    y: &mut f32,
                    emitted: &mut bool,
                    consumed: &mut usize,
                    out: &mut Vec<LaidOutLine>|
     -> bool {
        if let Some(limit) = max_y
            && *y + params.line_height > limit + 0.01
            && (*emitted || !allow_overflow_first)
        {
            return false;
        }
        let line = build_line(
            tokens,
            LineBox {
                start_x: line_start_x,
                y: *y,
                height: params.line_height,
                target_right: max_width,
                is_paragraph_end: is_para_end,
                em_width,
            },
            params,
        );
        *consumed = line.byte_range.end;
        *y += params.line_height;
        *emitted = true;
        out.push(line);
        true
    };

    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].clone();
        let line_start_x = if is_first_line { params.indent_px } else { 0.0 };
        let line_avail = (max_width - line_start_x).max(1.0);

        if line_tokens.is_empty() && tok.is_space && !is_first_line {
            consumed_end = consumed_end.max(tok.byte_range.end);
            i += 1;
            continue;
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
            if !try_push(
                std::mem::take(&mut line_tokens),
                line_start_x,
                false,
                &mut y,
                &mut emitted_any,
                &mut consumed_end,
                out_lines,
            ) {
                return (y, consumed_end, false);
            }
            line_w = 0.0;
            is_first_line = false;
            continue;
        }

        if line_tokens.is_empty() && tok.width > line_avail && !tok.is_space {
            let parts = split_overlong_token(tok, line_avail, params.letter_px, measurer);
            let mut part_iter = parts.into_iter().peekable();
            while let Some(part) = part_iter.next() {
                if part_iter.peek().is_some() {
                    if !try_push(
                        vec![part],
                        line_start_x,
                        false,
                        &mut y,
                        &mut emitted_any,
                        &mut consumed_end,
                        out_lines,
                    ) {
                        return (y, consumed_end, false);
                    }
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
        if !try_push(
            line_tokens,
            line_start_x,
            true,
            &mut y,
            &mut emitted_any,
            &mut consumed_end,
            out_lines,
        ) {
            return (y, consumed_end, false);
        }
        y += params.paragraph_gap_px;
    }

    (y, para_start + para.len(), true)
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
    let mut lines = Vec::new();
    let mut y = 0.0;
    let mut offset = 0usize;

    for raw_para in text.split('\n') {
        let para_start = offset;
        offset += raw_para.len() + 1;
        if raw_para.is_empty() {
            lines.push(LaidOutLine {
                y,
                height: params.line_height,
                byte_range: para_start..para_start,
                content_width: 0.0,
                justified: false,
                is_paragraph_end: true,
                font_scale: 1.0,
                image: None,
                segments: Vec::new(),
            });
            y += params.line_height + params.paragraph_gap_px;
            continue;
        }
        let (next_y, _, _) = layout_paragraph_limited(
            raw_para,
            ParagraphCtx {
                para_start,
                is_para_start: true,
                start_y: y,
                max_y: None,
                allow_overflow_first: true,
                em_width,
            },
            params,
            measurer,
            &mut lines,
        );
        y = next_y;
    }

    lines
}

fn clamp_char_boundary(text: &str, offset: usize) -> usize {
    let mut off = offset.min(text.len());
    while off > 0 && !text.is_char_boundary(off) {
        off -= 1;
    }
    off
}

/// Viewport-first single-page layout (R02): only processes paragraphs needed to fill `page_height`.
/// Guarantees forward progress (`end_offset > start_offset`) whenever `start_offset < text.len()`.
pub fn layout_one_page(
    text: &str,
    start_offset: usize,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> PageSlice {
    if text.is_empty() {
        return PageSlice {
            start_offset: 0,
            end_offset: 0,
            lines: Vec::new(),
            reached_eof: true,
        };
    }

    let start = clamp_char_boundary(text, start_offset);
    if start >= text.len() {
        return PageSlice {
            start_offset: text.len(),
            end_offset: text.len(),
            lines: Vec::new(),
            reached_eof: true,
        };
    }

    let em_width = measurer.em_width().max(1.0);
    let max_y = page_height.max(params.line_height);
    let mut lines = Vec::new();
    let mut y = 0.0;
    let mut cursor = start;

    while cursor < text.len() {
        let rest = &text[cursor..];
        let (para, has_lf) = match rest.find('\n') {
            Some(pos) => (&rest[..pos], true),
            None => (rest, false),
        };
        let is_para_start = cursor == 0 || text.as_bytes().get(cursor - 1) == Some(&b'\n');

        if para.is_empty() {
            if !lines.is_empty() && y + params.line_height > max_y + 0.01 {
                break;
            }
            lines.push(LaidOutLine {
                y,
                height: params.line_height,
                byte_range: cursor..(cursor + usize::from(has_lf)),
                content_width: 0.0,
                justified: false,
                is_paragraph_end: true,
                font_scale: 1.0,
                image: None,
                segments: Vec::new(),
            });
            y += params.line_height + params.paragraph_gap_px;
            cursor += usize::from(has_lf);
            continue;
        }

        // For very long single-line paragraphs (e.g., 100k chars without newline),
        // feed only a bounded prefix so one page layout never tokenizes the whole document.
        let max_slice = 8 * 1024;
        let (slice, is_chunk_truncated) = if para.len() > max_slice {
            let cut = clamp_char_boundary(para, max_slice);
            (&para[..cut], true)
        } else {
            (para, false)
        };

        let allow_overflow = lines.is_empty();
        let (next_y, consumed_end, finished_slice) = layout_paragraph_limited(
            slice,
            ParagraphCtx {
                para_start: cursor,
                is_para_start,
                start_y: y,
                max_y: Some(max_y),
                allow_overflow_first: allow_overflow,
                em_width,
            },
            params,
            measurer,
            &mut lines,
        );

        y = next_y;
        if finished_slice && !is_chunk_truncated {
            cursor += para.len() + usize::from(has_lf);
        } else {
            cursor = consumed_end.max(cursor + 1);
            cursor = clamp_char_boundary(text, cursor);
            break;
        }
    }

    // Guarantee forward progress even under degenerate parameters.
    if cursor <= start && start < text.len() {
        let step = text[start..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
        cursor = (start + step).min(text.len());
    }

    let reached_eof = cursor >= text.len();
    PageSlice {
        start_offset: start,
        end_offset: cursor,
        lines,
        reached_eof,
    }
}

/// Find the start offset of the final page by paginating forward from a bounded tail window.
pub fn find_last_page_start(
    text: &str,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> usize {
    if text.is_empty() {
        return 0;
    }
    let window = 64 * 1024;
    let mut start = if text.len() > window {
        let raw = clamp_char_boundary(text, text.len() - window);
        match text[raw..].find('\n') {
            Some(rel) => raw + rel + 1,
            None => raw,
        }
    } else {
        0
    };

    loop {
        let page = layout_one_page(text, start, page_height, params, measurer);
        if page.reached_eof || page.end_offset <= start {
            return start;
        }
        start = page.end_offset;
    }
}

/// R02: two-page spread requires each column to have at least 320 logical px.
pub fn should_use_spread(avail_width: f32, gap_px: f32) -> bool {
    (avail_width - gap_px) * 0.5 >= 320.0
}

/// Two-page spread layout. On odd final pages, `right` is `None` (never adds a fake empty page, T03).
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadSlice {
    pub left: PageSlice,
    pub right: Option<PageSlice>,
}

impl SpreadSlice {
    pub fn start_offset(&self) -> usize {
        self.left.start_offset
    }

    pub fn end_offset(&self) -> usize {
        self.right
            .as_ref()
            .map(|r| r.end_offset)
            .unwrap_or(self.left.end_offset)
    }

    pub fn reached_eof(&self) -> bool {
        self.right
            .as_ref()
            .map(|r| r.reached_eof)
            .unwrap_or(self.left.reached_eof)
    }
}

pub fn layout_spread_page(
    text: &str,
    start_offset: usize,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> SpreadSlice {
    let left = layout_one_page(text, start_offset, page_height, params, measurer);
    let right = if left.reached_eof {
        None
    } else {
        Some(layout_one_page(
            text,
            left.end_offset,
            page_height,
            params,
            measurer,
        ))
    };
    SpreadSlice { left, right }
}

/// Continuous scroll viewport slice using the exact same layout algorithm as pagination.
/// `extra_height` provides seamless lookahead for smooth vertical pixel scrolling.
pub fn layout_scroll_slice(
    text: &str,
    anchor_offset: usize,
    viewport_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> PageSlice {
    layout_one_page(text, anchor_offset, viewport_height, params, measurer)
}

/// Extract clean source UTF-8 text for a selection range without virtual justification spaces (T22).
pub fn extract_selected_text(text: &str, range: Range<usize>) -> String {
    if text.is_empty() || range.start == range.end {
        return String::new();
    }
    let a = clamp_char_boundary(text, range.start.min(range.end));
    let b = clamp_char_boundary(text, range.start.max(range.end));
    if a >= b {
        return String::new();
    }
    text[a..b].to_string()
}

/// Highlight rectangle in layout-local logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Compute selection highlight rectangles matching laid-out segment coordinates (T22).
pub fn selection_rects_for_lines(lines: &[LaidOutLine], range: Range<usize>) -> Vec<SelectionRect> {
    let sel_start = range.start.min(range.end);
    let sel_end = range.start.max(range.end);
    if sel_start >= sel_end {
        return Vec::new();
    }

    let mut rects = Vec::new();
    for line in lines {
        if line.byte_range.end <= sel_start || line.byte_range.start >= sel_end {
            continue;
        }
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        for seg in &line.segments {
            if seg.byte_range.end <= sel_start || seg.byte_range.start >= sel_end {
                continue;
            }
            let len = seg.text.len().max(1) as f32;
            let local_a = sel_start.saturating_sub(seg.byte_range.start) as f32 / len;
            let local_b = (sel_end.min(seg.byte_range.end) - seg.byte_range.start) as f32 / len;
            let sx = seg.x + seg.width * local_a.clamp(0.0, 1.0);
            let ex = seg.x + seg.width * local_b.clamp(0.0, 1.0);
            if sx < min_x {
                min_x = sx;
            }
            if ex > max_x {
                max_x = ex;
            }
        }
        if min_x < max_x {
            rects.push(SelectionRect {
                x: min_x,
                y: line.y,
                width: max_x - min_x,
                height: line.height,
            });
        }
    }
    rects
}

impl PageSlice {
    /// Approximate heap byte usage for enforcing the 12 MiB layout cache budget.
    pub fn approx_bytes(&self) -> usize {
        let mut bytes = std::mem::size_of::<Self>();
        for line in &self.lines {
            bytes += std::mem::size_of::<LaidOutLine>();
            if let Some(img) = &line.image
                && let Some(fb) = &img.fallback_text
            {
                bytes += fb.capacity();
            }
            for seg in &line.segments {
                bytes += std::mem::size_of::<PositionedSegment>() + seg.text.capacity();
            }
        }
        bytes
    }
}

/// Look up effective `InlineStyle` at `byte_offset` inside a `RichSection`.
fn style_at_offset(
    section: &RichSection,
    byte_offset: usize,
    base_bold: bool,
    base_heading: bool,
    base_muted: bool,
) -> InlineStyle {
    let mut st = InlineStyle {
        bold: base_bold,
        is_heading: base_heading,
        is_muted: base_muted,
        ..InlineStyle::default()
    };
    for sp in &section.inline_spans {
        if sp.byte_range.start <= byte_offset && byte_offset < sp.byte_range.end {
            st.bold |= sp.bold;
            st.italic |= sp.italic;
            st.underline |= sp.underline;
            st.code |= sp.code;
            st.superscript |= sp.superscript;
            if sp.link_index.is_some() {
                st.link_index = sp.link_index;
            }
        }
    }
    st
}

#[derive(Debug, Clone)]
struct RichToken {
    text: String,
    byte_range: Range<usize>,
    width: f32,
    is_space: bool,
    style: InlineStyle,
}

fn measure_styled_with_tracking(
    text: &str,
    style: InlineStyle,
    font_scale: f32,
    letter_px: f32,
    measurer: &mut impl TextMeasurer,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let eff_scale = if style.superscript {
        font_scale * 0.72
    } else {
        font_scale
    };
    if letter_px.abs() < f32::EPSILON {
        return measurer.measure_styled(text, style, eff_scale);
    }
    let mut total = 0.0;
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    for (i, g) in graphemes.iter().enumerate() {
        total += measurer.measure_styled(g, style, eff_scale);
        if i + 1 < graphemes.len() {
            total += letter_px;
        }
    }
    total.max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn tokenize_rich_slice(
    section: &RichSection,
    range: Range<usize>,
    base_bold: bool,
    base_heading: bool,
    base_muted: bool,
    font_scale: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
) -> Vec<RichToken> {
    let text = &section.text;
    let slice = &text[range.clone()];
    // Collect style transition boundaries within `range`.
    let mut cuts = vec![range.start, range.end];
    for sp in &section.inline_spans {
        if sp.byte_range.start > range.start && sp.byte_range.start < range.end {
            cuts.push(sp.byte_range.start);
        }
        if sp.byte_range.end > range.start && sp.byte_range.end < range.end {
            cuts.push(sp.byte_range.end);
        }
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut tokens = Vec::new();
    for win in cuts.windows(2) {
        let a = win[0];
        let b = win[1];
        if a >= b {
            continue;
        }
        let st = style_at_offset(section, a, base_bold, base_heading, base_muted);
        let sub = &text[a..b];
        match params.wrap {
            WrapPolicy::Grapheme => {
                for (rel, g) in sub.grapheme_indices(true) {
                    let is_ws = g.chars().all(char::is_whitespace);
                    let w = if is_ws {
                        measurer.space_width() * font_scale
                    } else {
                        measure_styled_with_tracking(g, st, font_scale, params.letter_px, measurer)
                    };
                    tokens.push(RichToken {
                        text: g.to_string(),
                        byte_range: (a + rel)..(a + rel + g.len()),
                        width: w,
                        is_space: is_ws,
                        style: st,
                    });
                }
            }
            WrapPolicy::Word => {
                let mut cur = 0usize;
                while cur < sub.len() {
                    let ch = sub[cur..].chars().next().expect("non-empty");
                    let is_ws = ch.is_whitespace();
                    let mut end = cur + ch.len_utf8();
                    while end < sub.len() {
                        let nx = sub[end..].chars().next().expect("non-empty");
                        if nx.is_whitespace() != is_ws {
                            break;
                        }
                        end += nx.len_utf8();
                    }
                    let piece = &sub[cur..end];
                    let w = if is_ws {
                        piece.chars().count().max(1) as f32 * measurer.space_width() * font_scale
                    } else {
                        measure_styled_with_tracking(
                            piece,
                            st,
                            font_scale,
                            params.letter_px,
                            measurer,
                        )
                    };
                    tokens.push(RichToken {
                        text: piece.to_string(),
                        byte_range: (a + cur)..(a + end),
                        width: w,
                        is_space: is_ws,
                        style: st,
                    });
                    cur = end;
                }
            }
        }
    }
    let _ = slice;
    tokens
}

fn split_overlong_rich_token(
    tok: RichToken,
    max_width: f32,
    font_scale: f32,
    letter_px: f32,
    measurer: &mut impl TextMeasurer,
) -> Vec<RichToken> {
    if tok.is_space || tok.width <= max_width {
        return vec![tok];
    }
    let mut parts = Vec::new();
    let mut chunk = String::new();
    let mut chunk_start = tok.byte_range.start;
    let mut chunk_w = 0.0;
    let eff_scale = if tok.style.superscript {
        font_scale * 0.72
    } else {
        font_scale
    };

    for (rel, g) in tok.text.grapheme_indices(true) {
        let gw = measurer.measure_styled(g, tok.style, eff_scale);
        let extra = if chunk.is_empty() { 0.0 } else { letter_px };
        if !chunk.is_empty() && chunk_w + extra + gw > max_width {
            let end = tok.byte_range.start + rel;
            parts.push(RichToken {
                text: std::mem::take(&mut chunk),
                byte_range: chunk_start..end,
                width: chunk_w.max(0.0),
                is_space: false,
                style: tok.style,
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
        parts.push(RichToken {
            text: chunk,
            byte_range: chunk_start..tok.byte_range.end,
            width: chunk_w.max(0.0),
            is_space: false,
            style: tok.style,
        });
    }
    parts
}

#[allow(clippy::too_many_arguments)]
fn build_rich_line(
    mut tokens: Vec<RichToken>,
    start_x: f32,
    y: f32,
    height: f32,
    target_right: f32,
    is_paragraph_end: bool,
    em_width: f32,
    font_scale: f32,
    effective_align: TextAlignment,
    align_hint: BlockAlignHint,
    params: &LayoutParams,
) -> LaidOutLine {
    let byte_start = tokens.first().map(|t| t.byte_range.start).unwrap_or(0);
    let byte_end = tokens
        .last()
        .map(|t| t.byte_range.end)
        .unwrap_or(byte_start);
    while tokens.last().is_some_and(|t| t.is_space) {
        tokens.pop();
    }

    let gap_between = if params.letter_px.abs() < f32::EPSILON {
        0.0
    } else {
        params.letter_px
    };

    let mut raw_width = 0.0;
    let mut space_count = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        if i > 0 && !tok.is_space && !tokens[i - 1].is_space {
            raw_width += gap_between;
        }
        raw_width += tok.width;
        if tok.is_space {
            space_count += 1;
        }
    }

    let avail = (target_right - start_x).max(0.0);
    let (base_x, extra_space_each) = match align_hint {
        BlockAlignHint::Center => (start_x + ((avail - raw_width).max(0.0) * 0.5), 0.0),
        BlockAlignHint::Right => (start_x + (avail - raw_width).max(0.0), 0.0),
        BlockAlignHint::Left => (start_x, 0.0),
        BlockAlignHint::Inherit => {
            let extra = if effective_align == TextAlignment::Justify
                && !is_paragraph_end
                && space_count > 0
                && raw_width < avail
            {
                ((avail - raw_width) / space_count as f32).min(0.5 * em_width * font_scale)
            } else {
                0.0
            };
            (start_x, extra)
        }
    };
    let justified = extra_space_each > 0.0;

    let mut x = base_x;
    let mut segments = Vec::with_capacity(tokens.len());
    for (i, tok) in tokens.into_iter().enumerate() {
        if i > 0
            && !tok.is_space
            && !segments
                .last()
                .is_some_and(|s: &PositionedSegment| s.is_space)
        {
            x += gap_between;
        }
        let w = if tok.is_space {
            tok.width + extra_space_each
        } else {
            tok.width
        };
        segments.push(PositionedSegment {
            text: tok.text,
            byte_range: tok.byte_range,
            x,
            width: w,
            is_space: tok.is_space,
            style: tok.style,
        });
        x += w;
    }

    LaidOutLine {
        y,
        height,
        byte_range: byte_start..byte_end,
        content_width: (x - base_x).max(0.0),
        justified,
        is_paragraph_end,
        font_scale,
        image: None,
        segments,
    }
}

/// Lay out one page of an EPUB `RichSection` honoring block/inline styles, aspect-preserved
/// illustrations, non-justified headings/code/captions (R02c), and exact UTF-8 byte offsets.
pub fn layout_rich_page(
    section: &RichSection,
    start_offset: usize,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
    images: &mut impl ImageMetricsProvider,
) -> PageSlice {
    let text = &section.text;
    if text.is_empty() {
        return PageSlice {
            start_offset: 0,
            end_offset: 0,
            lines: Vec::new(),
            reached_eof: true,
        };
    }

    let start = clamp_char_boundary(text, start_offset);
    if start >= text.len() {
        return PageSlice {
            start_offset: text.len(),
            end_offset: text.len(),
            lines: Vec::new(),
            reached_eof: true,
        };
    }

    let em_width = measurer.em_width().max(1.0);
    let max_y = page_height.max(params.line_height);
    let mut lines: Vec<LaidOutLine> = Vec::new();
    let mut y = 0.0f32;
    let mut cursor = start;

    for block in &section.blocks {
        if block.byte_range.end <= cursor {
            continue;
        }
        let b_start = block.byte_range.start.max(cursor);
        let b_end = block.byte_range.end.min(text.len());
        if b_start >= b_end {
            continue;
        }

        if block.kind == BlockKind::Image {
            let img_idx = section
                .images
                .iter()
                .position(|im| im.utf8_byte_offset == block.byte_range.start)
                .unwrap_or(0);
            let info = images.image_info(img_idx);
            let max_img_h = (max_y * 0.85).max(params.line_height * 2.0);
            let (draw_w, draw_h, fallback_text) = match info {
                ImageSizeInfo::Dimensions(iw, ih) if iw > 0 && ih > 0 => {
                    let iw_f = iw as f32;
                    let ih_f = ih as f32;
                    let scale = (params.column_width / iw_f).min(max_img_h / ih_f).min(1.0);
                    (iw_f * scale, ih_f * scale, None)
                }
                ImageSizeInfo::Dimensions(_, _) => (
                    params.column_width.min(280.0),
                    params.line_height * 1.8,
                    Some("그림을 불러올 수 없습니다".to_string()),
                ),
                ImageSizeInfo::Fallback(msg) => (
                    params.column_width.min(360.0),
                    params.line_height * 1.8,
                    Some(msg),
                ),
            };
            let need_h = draw_h + params.paragraph_gap_px;
            if !lines.is_empty() && y + draw_h > max_y + 0.01 {
                break;
            }
            let (fit_w, fit_h) = if lines.is_empty() && draw_h > max_y {
                let s = max_y / draw_h.max(1.0);
                (draw_w * s, draw_h * s)
            } else {
                (draw_w, draw_h)
            };
            let img_x = ((params.column_width - fit_w) * 0.5).max(0.0);
            lines.push(LaidOutLine {
                y,
                height: fit_h,
                byte_range: b_start..b_end,
                content_width: fit_w,
                justified: false,
                is_paragraph_end: true,
                font_scale: 1.0,
                image: Some(LaidOutImage {
                    image_index: img_idx,
                    x: img_x,
                    width: fit_w,
                    height: fit_h,
                    fallback_text,
                }),
                segments: Vec::new(),
            });
            y += need_h.min(fit_h + params.paragraph_gap_px);
            cursor = b_end;
            if cursor < text.len() && text.as_bytes().get(cursor) == Some(&b'\n') {
                cursor += 1;
            }
            continue;
        }

        // Non-image block: split by internal `\n` (from `<br/>` or `<pre>`).
        let base_heading = matches!(block.kind, BlockKind::Heading(_));
        let eff_scale = block.font_scale.max(0.75);
        let block_line_h = (params.line_height * eff_scale).round().max(12.0);
        // R02c: headings, preformatted, captions, list items, and rules never force justify.
        let eff_align = match block.kind {
            BlockKind::Paragraph | BlockKind::Quote => params.alignment,
            BlockKind::Heading(_)
            | BlockKind::ListItem
            | BlockKind::Preformatted
            | BlockKind::Caption
            | BlockKind::HorizontalRule
            | BlockKind::Image => TextAlignment::Left,
        };
        let extra_indent = block.extra_indent_em * em_width;
        let is_block_start = b_start == block.byte_range.start;

        let mut line_cursor = b_start;
        let mut first_in_block = is_block_start;
        let mut stopped_early = false;

        while line_cursor < b_end {
            let sub = &text[line_cursor..b_end];
            let (seg_end, has_br) = match sub.find('\n') {
                Some(rel) => (line_cursor + rel, true),
                None => (b_end, false),
            };
            if line_cursor == seg_end {
                if !lines.is_empty() && y + block_line_h > max_y + 0.01 {
                    stopped_early = true;
                    break;
                }
                lines.push(LaidOutLine {
                    y,
                    height: block_line_h,
                    byte_range: line_cursor..(seg_end + usize::from(has_br)),
                    content_width: 0.0,
                    justified: false,
                    is_paragraph_end: true,
                    font_scale: eff_scale,
                    image: None,
                    segments: Vec::new(),
                });
                y += block_line_h;
                line_cursor = seg_end + usize::from(has_br);
                first_in_block = false;
                continue;
            }

            let tokens = tokenize_rich_slice(
                section,
                line_cursor..seg_end,
                block.is_bold,
                base_heading,
                block.is_muted,
                eff_scale,
                params,
                measurer,
            );

            let mut cur_tokens: Vec<RichToken> = Vec::new();
            let mut cur_w = 0.0f32;
            let mut first_line_here = first_in_block;
            let mut i = 0usize;
            let mut consumed_end = line_cursor;

            while i < tokens.len() {
                let tok = tokens[i].clone();
                let para_indent =
                    if first_line_here && !base_heading && block.kind == BlockKind::Paragraph {
                        params.indent_px
                    } else {
                        0.0
                    };
                let start_x = extra_indent + para_indent;
                let line_avail = (params.column_width - start_x).max(16.0);

                if cur_tokens.is_empty() && tok.is_space && !first_line_here {
                    consumed_end = consumed_end.max(tok.byte_range.end);
                    i += 1;
                    continue;
                }
                let inter = if !cur_tokens.is_empty()
                    && !tok.is_space
                    && !cur_tokens.last().is_some_and(|t| t.is_space)
                    && params.letter_px.abs() >= f32::EPSILON
                {
                    params.letter_px
                } else {
                    0.0
                };

                if !cur_tokens.is_empty() && cur_w + inter + tok.width > line_avail {
                    if !lines.is_empty() && y + block_line_h > max_y + 0.01 {
                        stopped_early = true;
                        cursor = consumed_end;
                        break;
                    }
                    let line = build_rich_line(
                        std::mem::take(&mut cur_tokens),
                        start_x,
                        y,
                        block_line_h,
                        params.column_width,
                        false,
                        em_width,
                        eff_scale,
                        eff_align,
                        block.align_hint,
                        params,
                    );
                    consumed_end = line.byte_range.end;
                    y += block_line_h;
                    lines.push(line);
                    cur_w = 0.0;
                    first_line_here = false;
                    continue;
                }

                if cur_tokens.is_empty() && tok.width > line_avail && !tok.is_space {
                    let parts = split_overlong_rich_token(
                        tok,
                        line_avail,
                        eff_scale,
                        params.letter_px,
                        measurer,
                    );
                    let mut it = parts.into_iter().peekable();
                    while let Some(part) = it.next() {
                        if it.peek().is_some() {
                            if !lines.is_empty() && y + block_line_h > max_y + 0.01 {
                                stopped_early = true;
                                cursor = consumed_end;
                                break;
                            }
                            let line = build_rich_line(
                                vec![part],
                                start_x,
                                y,
                                block_line_h,
                                params.column_width,
                                false,
                                em_width,
                                eff_scale,
                                eff_align,
                                block.align_hint,
                                params,
                            );
                            consumed_end = line.byte_range.end;
                            y += block_line_h;
                            lines.push(line);
                            first_line_here = false;
                        } else {
                            cur_w = part.width;
                            cur_tokens.push(part);
                        }
                    }
                    if stopped_early {
                        break;
                    }
                    i += 1;
                    continue;
                }

                cur_w += inter + tok.width;
                cur_tokens.push(tok);
                i += 1;
            }

            if stopped_early {
                break;
            }

            if !cur_tokens.is_empty() {
                if !lines.is_empty() && y + block_line_h > max_y + 0.01 {
                    stopped_early = true;
                    cursor = consumed_end;
                    break;
                }
                let para_indent =
                    if first_line_here && !base_heading && block.kind == BlockKind::Paragraph {
                        params.indent_px
                    } else {
                        0.0
                    };
                let start_x = extra_indent + para_indent;
                let line = build_rich_line(
                    cur_tokens,
                    start_x,
                    y,
                    block_line_h,
                    params.column_width,
                    true,
                    em_width,
                    eff_scale,
                    eff_align,
                    block.align_hint,
                    params,
                );
                y += block_line_h;
                lines.push(line);
            }

            line_cursor = seg_end + usize::from(has_br);
            cursor = line_cursor;
            first_in_block = false;
        }

        if stopped_early {
            break;
        }
        let extra_gap = if base_heading {
            params.paragraph_gap_px + (params.line_height * 0.25)
        } else {
            params.paragraph_gap_px
        };
        y += extra_gap;
        cursor = b_end;
        if cursor < text.len() && text.as_bytes().get(cursor) == Some(&b'\n') {
            cursor += 1;
        }
    }

    if cursor <= start && start < text.len() {
        let step = text[start..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
        cursor = (start + step).min(text.len());
    }
    cursor = clamp_char_boundary(text, cursor);

    PageSlice {
        start_offset: start,
        end_offset: cursor,
        lines,
        reached_eof: cursor >= text.len(),
    }
}

pub fn layout_rich_spread_page(
    section: &RichSection,
    start_offset: usize,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
    images: &mut impl ImageMetricsProvider,
) -> SpreadSlice {
    let left = layout_rich_page(section, start_offset, page_height, params, measurer, images);
    let right = if left.reached_eof {
        None
    } else {
        Some(layout_rich_page(
            section,
            left.end_offset,
            page_height,
            params,
            measurer,
            images,
        ))
    };
    SpreadSlice { left, right }
}

pub fn layout_rich_scroll_slice(
    section: &RichSection,
    anchor_offset: usize,
    viewport_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
    images: &mut impl ImageMetricsProvider,
) -> PageSlice {
    layout_rich_page(
        section,
        anchor_offset,
        viewport_height,
        params,
        measurer,
        images,
    )
}

pub fn find_last_rich_page_start(
    section: &RichSection,
    page_height: f32,
    params: &LayoutParams,
    measurer: &mut impl TextMeasurer,
    images: &mut impl ImageMetricsProvider,
) -> usize {
    if section.text.is_empty() {
        return 0;
    }
    let mut start = 0usize;
    loop {
        let page = layout_rich_page(section, start, page_height, params, measurer, images);
        if page.reached_eof || page.end_offset <= start {
            return start;
        }
        start = page.end_offset;
    }
}

/// Default layout cache byte cap (12 MiB per plan).
pub const DEFAULT_LAYOUT_CACHE_BYTES: usize = 12 * 1024 * 1024;

/// Byte-budgeted LRU cache for laid-out `PageSlice`s.
pub struct LayoutByteCache<K: Eq + std::hash::Hash + Clone> {
    cap_bytes: usize,
    used_bytes: usize,
    entries: std::collections::HashMap<K, (PageSlice, usize)>,
    order: std::collections::VecDeque<K>,
}

impl<K: Eq + std::hash::Hash + Clone> LayoutByteCache<K> {
    pub fn new(cap_bytes: usize) -> Self {
        Self {
            cap_bytes: cap_bytes.max(1024),
            used_bytes: 0,
            entries: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
        }
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used_bytes = 0;
    }

    pub fn get(&mut self, key: &K) -> Option<PageSlice> {
        let slice = self.entries.get(key)?.0.clone();
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
        Some(slice)
    }

    pub fn insert(&mut self, key: K, slice: PageSlice) {
        let size = slice.approx_bytes();
        if let Some((_, old_size)) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old_size);
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                self.order.remove(pos);
            }
        }
        while self.used_bytes + size > self.cap_bytes && !self.order.is_empty() {
            if let Some(oldest) = self.order.pop_front()
                && let Some((_, old_size)) = self.entries.remove(&oldest)
            {
                self.used_bytes = self.used_bytes.saturating_sub(old_size);
            }
        }
        self.used_bytes += size;
        self.order.push_back(key.clone());
        self.entries.insert(key, (slice, size));
    }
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
        assert_eq!(offset, 6);
    }

    #[test]
    fn t02_single_page_pagination_handles_edges_at_320_and_1200() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let long_100k = "가".repeat(10_000); // Keeps unit test snappy while testing chunked single-line slice
        let cases = [
            "",
            "가",
            "\u{1100}\u{1161}\u{11A8}",
            "👨‍👩‍👧‍👦👨‍👩‍👧‍👦👨‍👩‍👧‍👦",
            "https://example.com/very/long/url/without/spaces/0123456789abcdef",
            long_100k.as_str(),
        ];

        for width in [320.0f32, 1200.0f32] {
            let params = LayoutParams {
                column_width: width,
                line_height: 30.0,
                letter_px: 0.0,
                paragraph_gap_px: 6.0,
                indent_px: 0.0,
                alignment: TextAlignment::Left,
                wrap: WrapPolicy::Word,
            };
            for text in cases {
                let mut offset = 0usize;
                let mut steps = 0usize;
                loop {
                    let page = layout_one_page(text, offset, 200.0, &params, &mut m);
                    assert!(text.is_char_boundary(page.start_offset));
                    assert!(text.is_char_boundary(page.end_offset));
                    if text.is_empty() {
                        assert!(page.reached_eof);
                        assert_eq!(page.end_offset, 0);
                        break;
                    }
                    assert!(page.end_offset > page.start_offset);
                    offset = page.end_offset;
                    steps += 1;
                    assert!(steps < 5000, "pagination did not terminate");
                    if page.reached_eof {
                        assert_eq!(offset, text.len());
                        break;
                    }
                }
            }
        }
    }

    #[test]
    fn t02_100k_no_newline_makes_clean_forward_progress() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 320.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 0.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let text = "가".repeat(100_000);
        let p1 = layout_one_page(&text, 0, 300.0, &params, &mut m);
        assert!(!p1.reached_eof);
        assert!(p1.end_offset > 0 && p1.end_offset < text.len());
        let p2 = layout_one_page(&text, p1.end_offset, 300.0, &params, &mut m);
        assert_eq!(p2.start_offset, p1.end_offset);
        assert!(p2.end_offset > p1.end_offset);
    }

    #[test]
    fn page_history_forward_backward_round_trip_and_progress() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 300.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 6.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let mut text = String::new();
        for i in 1..=60 {
            text.push_str(&format!("{i:04}번째 한글 문장입니다.\n"));
        }

        let mut hist = PageHistory::new();
        let mut seen = vec![0usize];
        loop {
            let page = layout_one_page(&text, hist.current_start(), 180.0, &params, &mut m);
            if page.reached_eof {
                assert_eq!(
                    PageHistory::progress_percent(text.len(), page.end_offset, page.reached_eof),
                    100.0
                );
                break;
            }
            hist.advance_to(page.end_offset);
            seen.push(page.end_offset);
        }
        assert!(seen.len() >= 4);

        while let Some(prev) = hist.go_prev() {
            seen.pop();
            assert_eq!(prev, *seen.last().expect("matching history start"));
        }
        assert_eq!(hist.current_start(), 0);
        assert_eq!(PageHistory::progress_percent(0, 0, true), 0.0);
    }

    #[test]
    fn t03_single_and_spread_cover_all_paragraphs_without_fake_blank_page() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 360.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 6.0,
            indent_px: 0.0,
            alignment: TextAlignment::Left,
            wrap: WrapPolicy::Word,
        };
        let mut text = String::new();
        for i in 1..=1000 {
            text.push_str(&format!("{i:06} 번째 한글 소설 문단입니다.\n"));
        }

        // Single mode exact coverage
        let mut offset = 0;
        let mut single_pages = 0;
        loop {
            let p = layout_one_page(&text, offset, 260.0, &params, &mut m);
            assert_eq!(p.start_offset, offset);
            assert!(p.end_offset > p.start_offset);
            offset = p.end_offset;
            single_pages += 1;
            if p.reached_eof {
                assert_eq!(offset, text.len());
                break;
            }
        }

        // Spread mode exact coverage & no fake empty page
        let mut soff = 0;
        let mut spread_pages = 0;
        loop {
            let sp = layout_spread_page(&text, soff, 260.0, &params, &mut m);
            assert_eq!(sp.start_offset(), soff);
            if sp.left.reached_eof {
                assert!(sp.right.is_none(), "odd final page must not add blank page");
                spread_pages += 1;
                assert_eq!(sp.end_offset(), text.len());
                break;
            }
            let r = sp.right.as_ref().expect("right page");
            assert_eq!(r.start_offset, sp.left.end_offset);
            spread_pages += 2;
            soff = sp.end_offset();
            if sp.reached_eof() {
                assert_eq!(soff, text.len());
                break;
            }
        }
        assert_eq!(single_pages, spread_pages);
        assert!(should_use_spread(700.0, 40.0));
        assert!(!should_use_spread(660.0, 40.0));
    }

    #[test]
    fn t04_t20_t22_anchor_justify_selection_and_cache_budget() {
        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let text = "가나 다라 마바 사아 자차 카타 파하 하파 타카 차자 아사 바마 라다 나가";
        let anchor_offset = text.find("자차").expect("anchor");
        let p_just = LayoutParams {
            column_width: 240.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 0.0,
            indent_px: 0.0,
            alignment: TextAlignment::Justify,
            wrap: WrapPolicy::Word,
        };
        let page = layout_one_page(text, anchor_offset, 34.0, &p_just, &mut m);
        assert!(
            page.lines[0].justified,
            "mid-paragraph page break line stays justified"
        );
        assert!((page.lines[0].right_edge() - 240.0).abs() <= 1.0);

        // Selection excludes virtual justification spaces (T22).
        let sel = extract_selected_text(text, anchor_offset..(anchor_offset + 13));
        assert_eq!(sel, "자차 카타");
        let rects = selection_rects_for_lines(&page.lines, anchor_offset..(anchor_offset + 13));
        assert!(!rects.is_empty());

        // Byte-budgeted LRU cache evicts cleanly.
        let mut cache = LayoutByteCache::new(1024);
        for i in 0..20usize {
            cache.insert(i, page.clone());
        }
        assert!(cache.used_bytes() <= 1024 || cache.len() == 1);
    }

    #[test]
    fn t05_rich_layout_aspect_ratio_emphasis_non_justify_heading_and_link_hitmap() {
        use reader_core::{BlockAnnotation, InlineSpan, SectionId, SectionImage};
        use std::collections::BTreeMap;

        struct MockImages;
        impl ImageMetricsProvider for MockImages {
            fn image_info(&mut self, idx: usize) -> ImageSizeInfo {
                if idx == 0 {
                    ImageSizeInfo::Dimensions(400, 200) // 2:1
                } else {
                    ImageSizeInfo::Fallback("그림을 불러올 수 없습니다".into())
                }
            }
        }

        let heading = "제1화 비 오는 날의 긴 제목입니다";
        let para = "가나 다라 마바 사아 자차 카타 파하 하파 타카 차자 아사 바마 각주[1]";
        let text = format!("{heading}\n{para}\n\u{FFFC}\n\u{FFFC}");
        let h_end = heading.len();
        let p_start = h_end + 1;
        let p_end = p_start + para.len();
        let img0_off = p_end + 1;
        let img1_off = img0_off + '\u{FFFC}'.len_utf8() + 1;
        let fn_start = text.find("각주[1]").expect("fn");
        let fn_end = fn_start + "각주[1]".len();

        let sec = RichSection {
            id: SectionId::epub_spine(0, "ch1.xhtml"),
            spine_index: 0,
            internal_path: "ch1.xhtml".into(),
            title: heading.into(),
            linear: true,
            text,
            hard_break_offsets: Vec::new(),
            blocks: vec![
                BlockAnnotation {
                    byte_range: 0..h_end,
                    kind: BlockKind::Heading(1),
                    align_hint: BlockAlignHint::Inherit,
                    extra_indent_em: 0.0,
                    font_scale: 1.4,
                    is_bold: true,
                    is_muted: false,
                },
                BlockAnnotation {
                    byte_range: p_start..p_end,
                    kind: BlockKind::Paragraph,
                    align_hint: BlockAlignHint::Inherit,
                    extra_indent_em: 0.0,
                    font_scale: 1.0,
                    is_bold: false,
                    is_muted: false,
                },
                BlockAnnotation {
                    byte_range: img0_off..(img0_off + '\u{FFFC}'.len_utf8()),
                    kind: BlockKind::Image,
                    align_hint: BlockAlignHint::Center,
                    extra_indent_em: 0.0,
                    font_scale: 1.0,
                    is_bold: false,
                    is_muted: false,
                },
                BlockAnnotation {
                    byte_range: img1_off..(img1_off + '\u{FFFC}'.len_utf8()),
                    kind: BlockKind::Image,
                    align_hint: BlockAlignHint::Center,
                    extra_indent_em: 0.0,
                    font_scale: 1.0,
                    is_bold: false,
                    is_muted: false,
                },
            ],
            inline_spans: vec![InlineSpan {
                byte_range: fn_start..fn_end,
                bold: false,
                italic: false,
                underline: true,
                code: false,
                superscript: true,
                link_index: Some(0),
            }],
            links: vec![reader_core::LinkTarget {
                target_path: "notes.xhtml".into(),
                fragment: Some("fn1".into()),
                is_footnote: true,
            }],
            images: vec![
                SectionImage {
                    utf8_byte_offset: img0_off,
                    resource_path: Some("img0.png".into()),
                    alt: "풍경".into(),
                    blocked_external: false,
                },
                SectionImage {
                    utf8_byte_offset: img1_off,
                    resource_path: None,
                    alt: "그림을 불러올 수 없습니다".into(),
                    blocked_external: false,
                },
            ],
            id_offsets: BTreeMap::new(),
        };

        let mut m = MockMeasurer {
            char_w: 20.0,
            space_w: 6.0,
            em_w: 20.0,
        };
        let params = LayoutParams {
            column_width: 240.0,
            line_height: 30.0,
            letter_px: 0.0,
            paragraph_gap_px: 6.0,
            indent_px: 0.0,
            alignment: TextAlignment::Justify,
            wrap: WrapPolicy::Word,
        };
        let page = layout_rich_page(&sec, 0, 900.0, &params, &mut m, &mut MockImages);
        assert!(page.reached_eof);

        // Heading is never force-justified (R02c).
        let h_line = &page.lines[0];
        assert!(!h_line.justified);
        assert!(h_line.segments[0].style.is_heading);

        // Paragraph non-final line IS justified.
        assert!(
            page.lines
                .iter()
                .any(|l| l.byte_range.start >= p_start && l.justified)
        );

        // Image 0 preserves exact 2:1 aspect ratio inside column width 240.
        let img0_line = page
            .lines
            .iter()
            .find(|l| l.image.as_ref().is_some_and(|i| i.image_index == 0))
            .expect("img0");
        let im0 = img0_line.image.as_ref().unwrap();
        assert!((im0.width - 240.0).abs() < 0.01);
        assert!((im0.height - 120.0).abs() < 0.01);

        // Image 1 renders fallback placeholder text.
        let img1_line = page
            .lines
            .iter()
            .find(|l| l.image.as_ref().is_some_and(|i| i.image_index == 1))
            .expect("img1");
        assert_eq!(
            img1_line.image.as_ref().unwrap().fallback_text.as_deref(),
            Some("그림을 불러올 수 없습니다")
        );

        // HitMap::link_at returns footnote link index 0.
        let fn_line = page
            .lines
            .iter()
            .find(|l| l.segments.iter().any(|s| s.style.link_index == Some(0)))
            .expect("fn line");
        let fn_seg = fn_line
            .segments
            .iter()
            .find(|s| s.style.link_index == Some(0))
            .unwrap();
        let hitmap = HitMap {
            lines: page.lines.clone(),
        };
        assert_eq!(hitmap.link_at(fn_seg.x + 2.0, fn_line.y + 4.0), Some(0));
    }

    #[test]
    fn t04_bookmark_anchor_survives_font_resize_width_and_mode_switches() {
        use reader_core::{Anchor, SectionId, resolve_anchor_in_text};

        let mut text = String::new();
        for i in 1..=200 {
            text.push_str(&format!("{i:04}번째 한글 소설 문장입니다.\n"));
        }
        let target_sentence = "0100번째 한글 소설 문장입니다.";
        let target_off = text.find(target_sentence).expect("target");
        let bookmark = Anchor::from_text(SectionId::txt_main(), &text, target_off);

        let configs = [
            (18.0f32, 360.0f32, 0u8), // Single 18px narrow
            (28.0f32, 360.0f32, 0u8), // Single 28px narrow
            (28.0f32, 760.0f32, 1u8), // Spread 28px wide
            (20.0f32, 760.0f32, 2u8), // Scroll 20px wide
        ];
        for (font_px, col_w, mode) in configs {
            let mut m = MockMeasurer {
                char_w: font_px,
                space_w: font_px * 0.3,
                em_w: font_px,
            };
            let params = LayoutParams {
                column_width: col_w,
                line_height: (font_px * 1.7).round(),
                letter_px: 0.0,
                paragraph_gap_px: (font_px * 0.4).round(),
                indent_px: 0.0,
                alignment: TextAlignment::Left,
                wrap: WrapPolicy::Word,
            };
            let (resolved, _) = resolve_anchor_in_text(&text, &bookmark);
            let slice = match mode {
                1 => layout_spread_page(&text, resolved, 500.0, &params, &mut m).left,
                2 => layout_scroll_slice(&text, resolved, 500.0, &params, &mut m),
                _ => layout_one_page(&text, resolved, 500.0, &params, &mut m),
            };
            assert!(
                slice.start_offset <= target_off && target_off < slice.end_offset,
                "bookmark missing for font={font_px} col={col_w} mode={mode}"
            );
            let joined: String = slice
                .lines
                .iter()
                .flat_map(|l| l.segments.iter().map(|s| s.text.as_str()))
                .collect();
            let norm_joined = joined.replace(' ', "");
            let norm_target = target_sentence.replace(' ', "");
            assert!(
                norm_joined.contains(&norm_target),
                "expected target sentence visible for font={font_px} col={col_w} mode={mode}, got {joined:?}"
            );
        }
    }
}
