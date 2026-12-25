//! Unified ReadingCanvas supporting Single, Spread (auto-fallback < 320px), Continuous Scroll,
//! EPUB rich blocks/inline styles/illustrations (32 MiB BGRA LRU cache), HitMap drag selection &
//! link hit-testing, and 12 MiB byte-budgeted LRU layout caching (R02 / R04 / T03 / T05 / T20 / T22).

use crate::image_cache::{CachedImageEntry, ImageLruCache, decode_epub_image};
use formats::EpubBook;
use gpui::{
    App, Bounds, Corners, Element, ElementId, Font, FontStyle, FontWeight, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, SharedString, Style, TextAlign, TextRun, UnderlineStyle,
    Window, WindowTextSystem, fill, font, point, px, size,
};
use layout::{
    DEFAULT_LAYOUT_CACHE_BYTES, HitMap, ImageMetricsProvider, ImageSizeInfo, InlineStyle,
    LayoutByteCache, LayoutParams, PageSlice, TextMeasurer, layout_one_page, layout_rich_page,
    layout_rich_scroll_slice, layout_rich_spread_page, layout_scroll_slice, layout_spread_page,
    selection_rects_for_lines, should_use_spread,
};
use reader_core::{RichSection, TextAlignment, ViewMode, WrapPolicy};
use std::ops::Range;
use std::sync::{Arc, Mutex};
use unicode_segmentation::UnicodeSegmentation;

pub fn make_gpui_font(family: &str, weight: u16) -> Font {
    let mut f = font(family.to_string());
    f.weight = FontWeight(weight as f32);
    f
}

pub fn make_styled_gpui_font(family: &str, base_weight: u16, style: InlineStyle) -> Font {
    let mut f = font(family.to_string());
    f.weight = if style.bold {
        FontWeight(base_weight.max(700) as f32)
    } else {
        FontWeight(base_weight as f32)
    };
    if style.italic {
        f.style = FontStyle::Italic;
    }
    f
}

pub struct GpuiMeasurer<'a> {
    pub ts: &'a WindowTextSystem,
    pub font: Font,
    pub font_size: Pixels,
    pub color: Hsla,
}

impl GpuiMeasurer<'_> {
    fn shape_width_with(&self, text: &str, f: &Font, fs: Pixels) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = TextRun {
            len: text.len(),
            font: f.clone(),
            color: self.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        self.ts
            .shape_line(SharedString::from(text.to_string()), fs, &[run], None)
            .width()
            .as_f32()
    }
}

impl TextMeasurer for GpuiMeasurer<'_> {
    fn measure_text(&mut self, text: &str) -> f32 {
        self.shape_width_with(text, &self.font, self.font_size)
    }

    fn space_width(&mut self) -> f32 {
        self.shape_width_with(" ", &self.font, self.font_size)
    }

    fn em_width(&mut self) -> f32 {
        self.shape_width_with("가", &self.font, self.font_size)
    }

    fn measure_styled(&mut self, text: &str, style: InlineStyle, font_scale: f32) -> f32 {
        let mut f = self.font.clone();
        if style.bold {
            f.weight = FontWeight(f.weight.0.max(700.0));
        }
        if style.italic {
            f.style = FontStyle::Italic;
        }
        let fs = px((self.font_size.as_f32() * font_scale).max(9.0));
        self.shape_width_with(text, &f, fs)
    }
}

pub struct CanvasImageProvider<'a> {
    pub doc_id: u64,
    pub book: &'a EpubBook,
    pub section: &'a RichSection,
    pub cache: &'a Arc<Mutex<ImageLruCache>>,
}

impl ImageMetricsProvider for CanvasImageProvider<'_> {
    fn image_info(&mut self, image_index: usize) -> ImageSizeInfo {
        let Some(img) = self.section.images.get(image_index) else {
            return ImageSizeInfo::Fallback("그림을 불러올 수 없습니다".into());
        };
        if img.blocked_external {
            return ImageSizeInfo::Fallback(if img.alt.is_empty() {
                "외부 그림이 차단되었습니다".into()
            } else {
                img.alt.clone()
            });
        }
        let Some(path) = &img.resource_path else {
            return ImageSizeInfo::Fallback(if img.alt.is_empty() {
                "그림을 불러올 수 없습니다".into()
            } else {
                img.alt.clone()
            });
        };
        let key = (self.doc_id, path.clone());
        let cached = self.cache.lock().ok().and_then(|mut c| c.get(&key));
        let entry = match cached {
            Some(e) => e,
            None => {
                let decoded = decode_epub_image(self.book, path);
                if let Ok(mut c) = self.cache.lock() {
                    c.insert(key, decoded.clone());
                }
                decoded
            }
        };
        match entry {
            CachedImageEntry::Ready { width, height, .. } => {
                ImageSizeInfo::Dimensions(width, height)
            }
            CachedImageEntry::Failed { reason } => {
                ImageSizeInfo::Fallback(if !img.alt.is_empty() {
                    img.alt.clone()
                } else if !reason.is_empty() {
                    format!("그림을 불러올 수 없습니다 ({reason})")
                } else {
                    "그림을 불러올 수 없습니다".into()
                })
            }
        }
    }
}

/// Cache key deliberately excludes colors so color-only theme edits never trigger re-layout (T15).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LayoutKey {
    pub doc_id: u64,
    pub section_index: usize,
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

    pub fn link_at(&self, win_x: f32, win_y: f32) -> Option<usize> {
        for col in &self.columns {
            if win_x >= col.x
                && win_x <= col.x + col.width
                && win_y >= col.y
                && win_y <= col.y + col.height
            {
                let local_x = win_x - col.x;
                let local_y = win_y - col.y;
                if let Some(idx) = col.hitmap.link_at(local_x, local_y) {
                    return Some(idx);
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
    pub section_index: usize,
    pub text: Arc<str>,
    pub epub_book: Option<Arc<EpubBook>>,
    pub image_cache: Arc<Mutex<ImageLruCache>>,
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
    pub heading_color: Hsla,
    pub muted_color: Hsla,
    pub link_color: Hsla,
    pub selection_bg: Hsla,
    pub divider_color: Hsla,
    pub match_bg: Hsla,
    pub active_match_bg: Hsla,
    pub search_matches: Vec<Range<usize>>,
    pub active_search_match: Option<Range<usize>>,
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
    doc_id: u64,
    columns: Vec<RenderedColumn>,
    divider_x: Option<f32>,
    divider_y: f32,
    divider_h: f32,
    font_family: String,
    base_weight: u16,
    font_size_px: f32,
    color: Hsla,
    heading_color: Hsla,
    muted_color: Hsla,
    link_color: Hsla,
    selection_bg: Hsla,
    divider_color: Hsla,
    match_bg: Hsla,
    active_match_bg: Hsla,
    search_matches: Vec<Range<usize>>,
    active_search_match: Option<Range<usize>>,
    letter_px: f32,
    selection: Option<Range<usize>>,
    rich_images: Vec<Option<String>>,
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
            section_index: self.section_index,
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
            font: gpui_font,
            font_size,
            color: self.text_color,
        };

        let mut rendered_cols = Vec::new();
        let mut divider_x = None;
        let (end_offset, reached_eof);
        let epub_sec = self
            .epub_book
            .as_deref()
            .and_then(|b| b.sections.get(self.section_index));
        let rich_images = epub_sec
            .map(|s| s.images.iter().map(|i| i.resource_path.clone()).collect())
            .unwrap_or_default();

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

            if let (Some(sec), Some(book)) = (epub_sec, self.epub_book.as_deref()) {
                let mut img_provider = CanvasImageProvider {
                    doc_id: self.doc_id,
                    book,
                    section: sec,
                    cache: &self.image_cache,
                };
                if use_spread {
                    let spread = layout_rich_spread_page(
                        sec,
                        self.start_offset,
                        page_h,
                        &params,
                        &mut measurer,
                        &mut img_provider,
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
                    let slice = layout_rich_scroll_slice(
                        sec,
                        self.start_offset,
                        page_h + line_h * 2.0,
                        &params,
                        &mut measurer,
                        &mut img_provider,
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
                            let computed = layout_rich_page(
                                sec,
                                self.start_offset,
                                page_h,
                                &params,
                                &mut measurer,
                                &mut img_provider,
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
            } else if use_spread {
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
            doc_id: self.doc_id,
            columns: rendered_cols,
            divider_x,
            divider_y: top_y + 8.0,
            divider_h: (page_h - 16.0).max(0.0),
            font_family: self.font_family.clone(),
            base_weight: self.font_weight,
            font_size_px: self.font_size_px,
            color: self.text_color,
            heading_color: self.heading_color,
            muted_color: self.muted_color,
            link_color: self.link_color,
            selection_bg: self.selection_bg,
            divider_color: self.divider_color,
            match_bg: self.match_bg,
            active_match_bg: self.active_match_bg,
            search_matches: self.search_matches.clone(),
            active_search_match: self.active_search_match.clone(),
            letter_px: self.letter_px,
            selection: self.selection.clone(),
            rich_images,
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
            // Paint search match highlights (excluded from LayoutKey so never triggers reflow).
            for mr in &prepaint.search_matches {
                let is_active = prepaint.active_search_match.as_ref() == Some(mr);
                let fill_color = if is_active {
                    prepaint.active_match_bg
                } else {
                    prepaint.match_bg
                };
                for r in selection_rects_for_lines(&col.slice.lines, mr.clone()) {
                    let ry = col.y + r.y;
                    if ry + r.height < clip_top || ry > clip_bot {
                        continue;
                    }
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(col.x + r.x), px(ry)),
                            size(px(r.width), px(r.height)),
                        ),
                        fill_color,
                    ));
                }
            }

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

                // Paint illustration or missing/blocked fallback placeholder.
                if let Some(img) = &line.image {
                    let img_bounds = Bounds::new(
                        point(px(col.x + img.x), px(ly)),
                        size(px(img.width), px(img.height)),
                    );
                    if let Some(fb) = &img.fallback_text {
                        window.paint_quad(fill(
                            img_bounds,
                            Hsla {
                                a: 0.08,
                                ..prepaint.muted_color
                            },
                        ));
                        let fb_font = make_gpui_font(&prepaint.font_family, 400);
                        let fb_fs = px((prepaint.font_size_px * 0.78).max(11.0));
                        let run = TextRun {
                            len: fb.len(),
                            font: fb_font,
                            color: prepaint.muted_color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(
                            SharedString::from(fb.clone()),
                            fb_fs,
                            &[run],
                            None,
                        );
                        let tx =
                            col.x + img.x + ((img.width - shaped.width().as_f32()).max(0.0) * 0.5);
                        let _ = shaped.paint(
                            point(px(tx), px(ly)),
                            px(img.height),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    } else if let Some(Some(res_path)) = prepaint.rich_images.get(img.image_index) {
                        let key = (prepaint.doc_id, res_path.clone());
                        let cached = self.image_cache.lock().ok().and_then(|mut c| c.get(&key));
                        if let Some(CachedImageEntry::Ready { render_image, .. }) = cached {
                            let _ = window.paint_image(
                                bounds,
                                img_bounds,
                                Corners::all(px(2.0)),
                                render_image,
                                0,
                                false,
                            );
                        }
                    }
                    continue;
                }

                for seg in &line.segments {
                    if seg.is_space {
                        continue;
                    }
                    let seg_font = make_styled_gpui_font(
                        &prepaint.font_family,
                        prepaint.base_weight,
                        seg.style,
                    );
                    let seg_scale = if seg.style.superscript {
                        line.font_scale * 0.72
                    } else {
                        line.font_scale
                    };
                    let seg_fs = px((prepaint.font_size_px * seg_scale).max(9.0));
                    let seg_color = if seg.style.link_index.is_some() {
                        prepaint.link_color
                    } else if seg.style.is_heading {
                        prepaint.heading_color
                    } else if seg.style.is_muted {
                        prepaint.muted_color
                    } else {
                        prepaint.color
                    };
                    let underline = if seg.style.underline || seg.style.link_index.is_some() {
                        Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(seg_color),
                            wavy: false,
                        })
                    } else {
                        None
                    };
                    let sup_dy = if seg.style.superscript {
                        -prepaint.font_size_px * 0.22
                    } else {
                        0.0
                    };

                    if prepaint.letter_px.abs() < f32::EPSILON {
                        let run = TextRun {
                            len: seg.text.len(),
                            font: seg_font,
                            color: seg_color,
                            background_color: None,
                            underline,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(
                            SharedString::from(seg.text.clone()),
                            seg_fs,
                            &[run],
                            None,
                        );
                        let _ = shaped.paint(
                            point(px(col.x + seg.x), px(ly + sup_dy)),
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
                                font: seg_font.clone(),
                                color: seg_color,
                                background_color: None,
                                underline,
                                strikethrough: None,
                            };
                            let shaped = window.text_system().shape_line(
                                SharedString::from(g.to_string()),
                                seg_fs,
                                &[run],
                                None,
                            );
                            let gw = shaped.width().as_f32();
                            let _ = shaped.paint(
                                point(px(gx), px(ly + sup_dy)),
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
