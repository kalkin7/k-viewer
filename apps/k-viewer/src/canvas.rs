//! Unified ReadingCanvas supporting Single, Spread (auto-fallback < 320px), Continuous Scroll,
//! HitMap drag selection, and 12 MiB byte-budgeted LRU layout caching (R02 / T03 / T20 / T22).

use gpui::{
    App, Bounds, Element, ElementId, Font, FontWeight, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, SharedString, Style, TextAlign, TextRun, Window, WindowTextSystem, fill,
    font, point, px, size,
};
use layout::{
    DEFAULT_LAYOUT_CACHE_BYTES, HitMap, LayoutByteCache, LayoutParams, PageSlice, TextMeasurer,
    layout_one_page, layout_scroll_slice, layout_spread_page, selection_rects_for_lines,
    should_use_spread,
};
use reader_core::{TextAlignment, ViewMode, WrapPolicy};
use std::ops::Range;
use std::sync::{Arc, Mutex};
use unicode_segmentation::UnicodeSegmentation;

pub fn make_gpui_font(family: &str, weight: u16) -> Font {
    let mut f = font(family.to_string());
    f.weight = FontWeight(weight as f32);
    f
}

pub struct GpuiMeasurer<'a> {
    pub ts: &'a WindowTextSystem,
    pub font: Font,
    pub font_size: Pixels,
    pub color: Hsla,
}

impl GpuiMeasurer<'_> {
    fn shape_width(&self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color: self.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        self.ts
            .shape_line(
                SharedString::from(text.to_string()),
                self.font_size,
                &[run],
                None,
            )
            .width()
            .as_f32()
    }
}

impl TextMeasurer for GpuiMeasurer<'_> {
    fn measure_text(&mut self, text: &str) -> f32 {
        self.shape_width(text)
    }

    fn space_width(&mut self) -> f32 {
        self.shape_width(" ")
    }

    fn em_width(&mut self) -> f32 {
        self.shape_width("가")
    }
}

/// Cache key deliberately excludes colors so color-only theme edits never trigger re-layout (T15).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LayoutKey {
    pub doc_id: u64,
    pub mode: u8,
    pub col_w_tenths: u32,
    pub page_h_tenths: u32,
    pub font_family: String,
    pub font_weight: u16,
    pub font_size_tenths: u32,
    pub line_height_tenths: u32,
    pub letter_tenths: i32,
    pub para_em_tenths: u32,
    pub indent_tenths: u32,
    pub align: u8,
    pub wrap: u8,
}

#[derive(Debug, Clone)]
pub struct ColumnBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub hitmap: HitMap,
}

pub struct SharedLayoutState {
    pub active_key: Option<LayoutKey>,
    pub cache: LayoutByteCache<(LayoutKey, usize)>,
    pub layout_revisions: u64,
    pub last_start_offset: usize,
    pub last_end_offset: usize,
    pub last_reached_eof: bool,
    pub last_page_h: f32,
    pub last_col_w: f32,
    pub last_used_spread: bool,
    pub last_scroll_offset_y: f32,
    pub columns: Vec<ColumnBox>,
}

impl SharedLayoutState {
    pub fn new() -> Self {
        Self {
            active_key: None,
            cache: LayoutByteCache::new(DEFAULT_LAYOUT_CACHE_BYTES),
            layout_revisions: 0,
            last_start_offset: 0,
            last_end_offset: 0,
            last_reached_eof: true,
            last_page_h: 600.0,
            last_col_w: 760.0,
            last_used_spread: false,
            last_scroll_offset_y: 0.0,
            columns: Vec::new(),
        }
    }

    pub fn byte_offset_at(&self, win_x: f32, win_y: f32) -> Option<usize> {
        for col in &self.columns {
            if win_x >= col.x - 16.0
                && win_x <= col.x + col.width + 16.0
                && win_y >= col.y - 8.0
                && win_y <= col.y + col.height + 8.0
            {
                let local_x = (win_x - col.x).clamp(0.0, col.width);
                let local_y = (win_y - col.y).clamp(0.0, col.height);
                if let Some(off) = col.hitmap.byte_offset_at(local_x, local_y) {
                    return Some(off);
                }
            }
        }
        None
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.columns.clear();
        self.active_key = None;
    }
}

pub struct ReadingCanvas {
    pub doc_id: u64,
    pub text: Arc<str>,
    pub start_offset: usize,
    pub scroll_pixel_offset: f32,
    pub view_mode: ViewMode,
    pub font_family: String,
    pub font_weight: u16,
    pub font_size_px: f32,
    pub line_height_mult: f32,
    pub letter_px: f32,
    pub paragraph_em: f32,
    pub indent_em: f32,
    pub max_column_px: f32,
    pub gap_px: f32,
    pub margin_px: [f32; 4], // [top, right, bottom, left]
    pub alignment: TextAlignment,
    pub wrap: WrapPolicy,
    pub text_color: Hsla,
    pub selection_bg: Hsla,
    pub divider_color: Hsla,
    pub selection: Option<Range<usize>>,
    pub state: Arc<Mutex<SharedLayoutState>>,
}

struct RenderedColumn {
    slice: PageSlice,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

pub struct CanvasPrepaint {
    columns: Vec<RenderedColumn>,
    divider_x: Option<f32>,
    divider_y: f32,
    divider_h: f32,
    font: Font,
    font_size: Pixels,
    color: Hsla,
    selection_bg: Hsla,
    divider_color: Hsla,
    letter_px: f32,
    selection: Option<Range<usize>>,
}

impl Element for ReadingCanvas {
    type RequestLayoutState = ();
    type PrepaintState = CanvasPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let [pad_top, pad_right, pad_bottom, pad_left] = self.margin_px;
        let avail_w = (bounds.size.width.as_f32() - pad_left - pad_right).max(160.0);
        let line_h = (self.font_size_px * self.line_height_mult)
            .round()
            .max(12.0);
        let page_h = (bounds.size.height.as_f32() - pad_top - pad_bottom).max(line_h);
        let use_spread =
            self.view_mode == ViewMode::Spread && should_use_spread(avail_w, self.gap_px);

        let col_w = if use_spread {
            ((avail_w - self.gap_px) * 0.5).min(self.max_column_px)
        } else {
            avail_w.min(self.max_column_px)
        };
        let total_w = if use_spread {
            col_w * 2.0 + self.gap_px
        } else {
            col_w
        };
        let left_x = bounds.origin.x.as_f32() + pad_left + ((avail_w - total_w) * 0.5);
        let top_y = bounds.origin.y.as_f32() + pad_top;

        let key = LayoutKey {
            doc_id: self.doc_id,
            mode: match (self.view_mode, use_spread) {
                (ViewMode::Spread, true) => 1,
                (ViewMode::Scroll, _) => 2,
                _ => 0,
            },
            col_w_tenths: (col_w * 10.0).round() as u32,
            page_h_tenths: (page_h * 10.0).round() as u32,
            font_family: self.font_family.clone(),
            font_weight: self.font_weight,
            font_size_tenths: (self.font_size_px * 10.0).round() as u32,
            line_height_tenths: (self.line_height_mult * 10.0).round() as u32,
            letter_tenths: (self.letter_px * 10.0).round() as i32,
            para_em_tenths: (self.paragraph_em * 10.0).round() as u32,
            indent_tenths: (self.indent_em * 10.0).round() as u32,
            align: match self.alignment {
                TextAlignment::Left => 0,
                TextAlignment::Justify => 1,
            },
            wrap: match self.wrap {
                WrapPolicy::Word => 0,
                WrapPolicy::Grapheme => 1,
            },
        };

        let gpui_font = make_gpui_font(&self.font_family, self.font_weight);
        let font_size = px(self.font_size_px);
        let params = LayoutParams {
            column_width: col_w,
            line_height: line_h,
            letter_px: self.letter_px,
            paragraph_gap_px: (self.font_size_px * self.paragraph_em).round(),
            indent_px: self.font_size_px * self.indent_em,
            alignment: self.alignment,
            wrap: self.wrap,
        };

        let mut measurer = GpuiMeasurer {
            ts: window.text_system(),
            font: gpui_font.clone(),
            font_size,
            color: self.text_color,
        };

        let mut rendered_cols = Vec::new();
        let mut divider_x = None;
        let (end_offset, reached_eof);

        {
            let mut st = self.state.lock().expect("layout state lock");
            if st.active_key.as_ref() != Some(&key) {
                st.active_key = Some(key.clone());
                st.layout_revisions += 1;
            }
            st.last_col_w = col_w;
            st.last_page_h = page_h;
            st.last_used_spread = use_spread;
            st.last_start_offset = self.start_offset;
            st.last_scroll_offset_y = self.scroll_pixel_offset;

            if use_spread {
                let spread = layout_spread_page(
                    &self.text,
                    self.start_offset,
                    page_h,
                    &params,
                    &mut measurer,
                );
                end_offset = spread.end_offset();
                reached_eof = spread.reached_eof();
                rendered_cols.push(RenderedColumn {
                    slice: spread.left,
                    x: left_x,
                    y: top_y,
                    width: col_w,
                    height: page_h,
                });
                if let Some(right) = spread.right {
                    divider_x = Some(left_x + col_w + self.gap_px * 0.5);
                    rendered_cols.push(RenderedColumn {
                        slice: right,
                        x: left_x + col_w + self.gap_px,
                        y: top_y,
                        width: col_w,
                        height: page_h,
                    });
                }
            } else if self.view_mode == ViewMode::Scroll {
                let slice = layout_scroll_slice(
                    &self.text,
                    self.start_offset,
                    page_h + line_h * 2.0,
                    &params,
                    &mut measurer,
                );
                end_offset = slice.end_offset;
                reached_eof = slice.reached_eof;
                rendered_cols.push(RenderedColumn {
                    slice,
                    x: left_x,
                    y: top_y - self.scroll_pixel_offset,
                    width: col_w,
                    height: page_h + line_h * 2.0,
                });
            } else {
                let ck = (key, self.start_offset);
                let slice = match st.cache.get(&ck) {
                    Some(hit) => hit,
                    None => {
                        let computed = layout_one_page(
                            &self.text,
                            self.start_offset,
                            page_h,
                            &params,
                            &mut measurer,
                        );
                        st.cache.insert(ck, computed.clone());
                        computed
                    }
                };
                end_offset = slice.end_offset;
                reached_eof = slice.reached_eof;
                rendered_cols.push(RenderedColumn {
                    slice,
                    x: left_x,
                    y: top_y,
                    width: col_w,
                    height: page_h,
                });
            }

            st.last_end_offset = end_offset;
            st.last_reached_eof = reached_eof;
            st.columns = rendered_cols
                .iter()
                .map(|c| ColumnBox {
                    x: c.x,
                    y: c.y,
                    width: c.width,
                    height: c.height,
                    hitmap: HitMap {
                        lines: c.slice.lines.clone(),
                    },
                })
                .collect();
        }

        CanvasPrepaint {
            columns: rendered_cols,
            divider_x,
            divider_y: top_y + 8.0,
            divider_h: (page_h - 16.0).max(0.0),
            font: gpui_font,
            font_size,
            color: self.text_color,
            selection_bg: self.selection_bg,
            divider_color: self.divider_color,
            letter_px: self.letter_px,
            selection: self.selection.clone(),
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(dx) = prepaint.divider_x {
            window.paint_quad(fill(
                Bounds::new(
                    point(px(dx), px(prepaint.divider_y)),
                    size(px(1.0), px(prepaint.divider_h)),
                ),
                prepaint.divider_color,
            ));
        }

        let clip_top = bounds.origin.y.as_f32();
        let clip_bot = clip_top + bounds.size.height.as_f32();

        for col in &prepaint.columns {
            if let Some(sel) = &prepaint.selection {
                for r in selection_rects_for_lines(&col.slice.lines, sel.clone()) {
                    let ry = col.y + r.y;
                    if ry + r.height < clip_top || ry > clip_bot {
                        continue;
                    }
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(col.x + r.x), px(ry)),
                            size(px(r.width), px(r.height)),
                        ),
                        prepaint.selection_bg,
                    ));
                }
            }

            for line in &col.slice.lines {
                let ly = col.y + line.y;
                if ly + line.height < clip_top || ly > clip_bot {
                    continue;
                }
                for seg in &line.segments {
                    if seg.is_space {
                        continue;
                    }
                    if prepaint.letter_px.abs() < f32::EPSILON {
                        let run = TextRun {
                            len: seg.text.len(),
                            font: prepaint.font.clone(),
                            color: prepaint.color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(
                            SharedString::from(seg.text.clone()),
                            prepaint.font_size,
                            &[run],
                            None,
                        );
                        let _ = shaped.paint(
                            point(px(col.x + seg.x), px(ly)),
                            px(line.height),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    } else {
                        let mut gx = col.x + seg.x;
                        for g in seg.text.graphemes(true) {
                            let run = TextRun {
                                len: g.len(),
                                font: prepaint.font.clone(),
                                color: prepaint.color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            };
                            let shaped = window.text_system().shape_line(
                                SharedString::from(g.to_string()),
                                prepaint.font_size,
                                &[run],
                                None,
                            );
                            let gw = shaped.width().as_f32();
                            let _ = shaped.paint(
                                point(px(gx), px(ly)),
                                px(line.height),
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                            gx += gw + prepaint.letter_px;
                        }
                    }
                }
            }
        }
    }
}
