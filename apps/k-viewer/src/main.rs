//! k-viewer M1: Single-page TXT reader with multi-encoding detection, CSD titlebar,
//! explorer drag-drop, keyboard/mouse/wheel navigation, and latency benchmark mode.

use formats::{TextEncoding, TxtDocument, load_txt};
use gpui::{
    App, AppContext, Bounds, Context, Element, ElementId, Entity, ExternalPaths, FocusHandle,
    Focusable, Font, FontWeight, GlobalElementId, Hsla, InspectorElementId, InteractiveElement,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    PathPromptOptions, Pixels, Point, Render, Rgba, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Style, Styled, TextAlign, TextRun, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowOptions, WindowTextSystem, div, font, point, px, size,
};
use layout::{
    LayoutParams, PageHistory, PageSlice, TextMeasurer, find_last_page_start, layout_one_page,
};
use reader_core::{Settings, TextAlignment, ThemeColors, ThemePreset, parse_hex_color};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

const MARGIN_X: f32 = 36.0;
const MARGIN_Y: f32 = 32.0;
const PAGE_CACHE_LIMIT: usize = 64;
const CLICK_DRAG_THRESHOLD_PX: f32 = 4.0;

#[derive(Debug, Clone)]
struct CliArgs {
    file_path: Option<PathBuf>,
    bench: bool,
    report_path: Option<PathBuf>,
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args_os().skip(1);
    let mut file_path = None;
    let mut bench = false;
    let mut report_path = None;
    while let Some(arg) = args.next() {
        if arg == "--m1-bench" {
            bench = true;
        } else if arg == "--report" {
            report_path = args.next().map(PathBuf::from);
        } else if file_path.is_none() {
            file_path = Some(PathBuf::from(arg));
        }
    }
    CliArgs {
        file_path,
        bench,
        report_path,
    }
}

fn hex_to_hsla(hex: &str) -> Hsla {
    let (r, g, b) = parse_hex_color(hex).unwrap_or((0x41, 0x3B, 0x30));
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

fn theme_bar_bg(preset: ThemePreset, colors: &ThemeColors) -> Hsla {
    match preset {
        ThemePreset::Paper => hex_to_hsla("#FAF8F2"),
        ThemePreset::Light => hex_to_hsla("#FFFFFF"),
        ThemePreset::Dark => hex_to_hsla("#292C30"),
        ThemePreset::Custom => hex_to_hsla(&colors.background),
    }
}

/// Theme-aware accent color (fixes low-contrast dark-theme active buttons).
fn theme_accent(preset: ThemePreset) -> Hsla {
    match preset {
        ThemePreset::Paper => hex_to_hsla("#276C60"),
        ThemePreset::Light => hex_to_hsla("#216755"),
        ThemePreset::Dark => hex_to_hsla("#90CBB8"),
        ThemePreset::Custom => hex_to_hsla("#276C60"),
    }
}

fn resolve_korean_font_name(requested: &str, available: &[String]) -> (String, bool) {
    let candidates: &[&str] = match requested {
        "바탕" | "Batang" => &["바탕", "Batang", "바탕체", "BatangChe"],
        "맑은 고딕" | "Malgun Gothic" => &["맑은 고딕", "Malgun Gothic"],
        _ => std::slice::from_ref(&requested),
    };
    for cand in candidates {
        if let Some(found) = available.iter().find(|n| n.eq_ignore_ascii_case(cand)) {
            return (found.clone(), true);
        }
    }
    if let Some(fallback) = available
        .iter()
        .find(|n| n.eq_ignore_ascii_case("Malgun Gothic") || n == &"맑은 고딕")
    {
        return (fallback.clone(), false);
    }
    (".SystemUIFont".to_string(), false)
}

fn make_gpui_font(family: &str, weight: u16) -> Font {
    let mut f = font(family.to_string());
    f.weight = FontWeight(weight as f32);
    f
}

struct GpuiMeasurer<'a> {
    ts: &'a WindowTextSystem,
    font: Font,
    font_size: Pixels,
    color: Hsla,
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LayoutKey {
    doc_id: u64,
    col_w_tenths: u32,
    page_h_tenths: u32,
    font_family: String,
    font_weight: u16,
    font_size_tenths: u32,
    line_height_tenths: u32,
    letter_tenths: i32,
    para_em_tenths: u32,
    align: u8,
}

struct CachedLayoutState {
    key: Option<LayoutKey>,
    pages: HashMap<usize, PageSlice>,
    order: Vec<usize>,
    last_page_end: usize,
    last_reached_eof: bool,
    last_page_h: f32,
    last_col_w: f32,
}

impl CachedLayoutState {
    fn new() -> Self {
        Self {
            key: None,
            pages: HashMap::new(),
            order: Vec::new(),
            last_page_end: 0,
            last_reached_eof: true,
            last_page_h: 600.0,
            last_col_w: 760.0,
        }
    }

    fn ensure_key(&mut self, key: LayoutKey) {
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.pages.clear();
            self.order.clear();
        }
    }

    fn get(&self, offset: usize) -> Option<&PageSlice> {
        self.pages.get(&offset)
    }

    fn insert(&mut self, offset: usize, slice: PageSlice) {
        if self.pages.contains_key(&offset) {
            return;
        }
        if self.order.len() >= PAGE_CACHE_LIMIT {
            let evict = self.order.remove(0);
            self.pages.remove(&evict);
        }
        self.order.push(offset);
        self.pages.insert(offset, slice);
    }
}

struct PagePrepaint {
    slice: PageSlice,
    font: Font,
    font_size: Pixels,
    color: Hsla,
    letter_px: f32,
    col_left: f32,
    top_y: f32,
}

struct PageCanvas {
    doc_id: u64,
    text: Arc<str>,
    start_offset: usize,
    font_family: String,
    font_weight: u16,
    font_size_px: f32,
    line_height_mult: f32,
    letter_px: f32,
    paragraph_em: f32,
    max_column_px: f32,
    alignment: TextAlignment,
    text_color: Hsla,
    cache: Arc<Mutex<CachedLayoutState>>,
}

impl Element for PageCanvas {
    type RequestLayoutState = ();
    type PrepaintState = PagePrepaint;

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
        let avail_w = (bounds.size.width.as_f32() - MARGIN_X * 2.0).max(160.0);
        let col_w = avail_w.min(self.max_column_px);
        let col_left = bounds.origin.x.as_f32() + ((bounds.size.width.as_f32() - col_w) * 0.5);
        let top_y = bounds.origin.y.as_f32() + MARGIN_Y;
        let line_h = (self.font_size_px * self.line_height_mult)
            .round()
            .max(12.0);
        let page_h = (bounds.size.height.as_f32() - MARGIN_Y * 2.0).max(line_h);

        let key = LayoutKey {
            doc_id: self.doc_id,
            col_w_tenths: (col_w * 10.0).round() as u32,
            page_h_tenths: (page_h * 10.0).round() as u32,
            font_family: self.font_family.clone(),
            font_weight: self.font_weight,
            font_size_tenths: (self.font_size_px * 10.0).round() as u32,
            line_height_tenths: (self.line_height_mult * 10.0).round() as u32,
            letter_tenths: (self.letter_px * 10.0).round() as i32,
            para_em_tenths: (self.paragraph_em * 10.0).round() as u32,
            align: match self.alignment {
                TextAlignment::Left => 0,
                TextAlignment::Justify => 1,
            },
        };

        let gpui_font = make_gpui_font(&self.font_family, self.font_weight);
        let font_size = px(self.font_size_px);

        let slice = {
            let mut guard = self.cache.lock().expect("cache lock");
            guard.ensure_key(key);
            guard.last_page_h = page_h;
            guard.last_col_w = col_w;
            let cached = guard.get(self.start_offset).cloned();
            let s = match cached {
                Some(hit) => hit,
                None => {
                    let params = LayoutParams {
                        column_width: col_w,
                        line_height: line_h,
                        letter_px: self.letter_px,
                        paragraph_gap_px: (self.font_size_px * self.paragraph_em).round(),
                        indent_px: 0.0,
                        alignment: self.alignment,
                        wrap: reader_core::WrapPolicy::Word,
                    };
                    let mut measurer = GpuiMeasurer {
                        ts: window.text_system(),
                        font: gpui_font.clone(),
                        font_size,
                        color: self.text_color,
                    };
                    let computed = layout_one_page(
                        &self.text,
                        self.start_offset,
                        page_h,
                        &params,
                        &mut measurer,
                    );
                    guard.insert(self.start_offset, computed.clone());
                    computed
                }
            };
            guard.last_page_end = s.end_offset;
            guard.last_reached_eof = s.reached_eof;
            s
        };

        PagePrepaint {
            slice,
            font: gpui_font,
            font_size,
            color: self.text_color,
            letter_px: self.letter_px,
            col_left,
            top_y,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for line in &prepaint.slice.lines {
            let ly = prepaint.top_y + line.y;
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
                        point(px(prepaint.col_left + seg.x), px(ly)),
                        px(line.height),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                } else {
                    let mut gx = prepaint.col_left + seg.x;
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

struct KViewerApp {
    focus_handle: FocusHandle,
    doc: Option<TxtDocument>,
    doc_id: u64,
    history: PageHistory,
    settings: Settings,
    resolved_font: String,
    cache: Arc<Mutex<CachedLayoutState>>,
    error_banner: Option<String>,
    encoding_warning: bool,
    mouse_down_pos: Option<Point<Pixels>>,
    stage_width: f32,
    bench_mode: bool,
    bench_report: Option<PathBuf>,
    start_instant: Instant,
    frame_count: usize,
    bench_done: bool,
}

impl Focusable for KViewerApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl KViewerApp {
    fn new(
        focus_handle: FocusHandle,
        initial_path: Option<PathBuf>,
        bench_mode: bool,
        bench_report: Option<PathBuf>,
        start_instant: Instant,
    ) -> Self {
        let mut app = Self {
            focus_handle,
            doc: None,
            doc_id: 0,
            history: PageHistory::new(),
            settings: Settings::default(),
            resolved_font: String::new(),
            cache: Arc::new(Mutex::new(CachedLayoutState::new())),
            error_banner: None,
            encoding_warning: false,
            mouse_down_pos: None,
            stage_width: 1080.0,
            bench_mode,
            bench_report,
            start_instant,
            frame_count: 0,
            bench_done: false,
        };
        if let Some(p) = initial_path {
            app.open_path(&p, None);
        }
        app
    }

    fn ensure_font_resolved(&mut self, window: &Window) {
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
    }

    fn open_path(&mut self, path: &Path, override_enc: Option<TextEncoding>) {
        match load_txt(path, override_enc) {
            Ok(doc) => {
                let keep_offset = if self.doc.as_ref().and_then(|d| d.path.as_deref()) == Some(path)
                {
                    self.history.current_start().min(doc.text.len())
                } else {
                    0
                };
                self.doc_id += 1;
                self.encoding_warning = !doc.detection.confident || doc.detection.had_replacement;
                self.doc = Some(doc);
                self.error_banner = None;
                self.history.reset_to_offset(keep_offset);
                if let Ok(mut g) = self.cache.lock() {
                    g.pages.clear();
                    g.order.clear();
                }
            }
            Err(err) => {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.error_banner = Some(format!("'{name}' 열기 실패: {err}"));
            }
        }
    }

    fn prompt_open_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from("TXT 파일 열기")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.open_path(&first, None);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn reload_with_encoding(&mut self, enc: TextEncoding) {
        if let Some(path) = self.doc.as_ref().and_then(|d| d.path.clone()) {
            self.open_path(&path, Some(enc));
        }
    }

    fn layout_params_snapshot(&self, col_w: f32) -> LayoutParams {
        LayoutParams {
            column_width: col_w,
            line_height: (self.settings.font.size_px * self.settings.font.line_height)
                .round()
                .max(12.0),
            letter_px: self.settings.font.letter_px,
            paragraph_gap_px: (self.settings.font.size_px * self.settings.font.paragraph_em)
                .round(),
            indent_px: 0.0,
            alignment: self.settings.view.alignment,
            wrap: reader_core::WrapPolicy::Word,
        }
    }

    fn next_page(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let (end_offset, reached_eof) = self
            .cache
            .lock()
            .map(|g| (g.last_page_end, g.last_reached_eof))
            .unwrap_or((0, true));
        if !reached_eof {
            self.history.advance_to(end_offset);
        }
    }

    fn prev_page(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let _ = self.history.go_prev();
    }

    fn go_home(&mut self) {
        if self.doc.is_some() {
            self.history.go_home();
        }
    }

    fn go_end(&mut self, window: &Window) {
        let Some(doc) = &self.doc else {
            return;
        };
        let (col_w, page_h) = self
            .cache
            .lock()
            .map(|g| (g.last_col_w, g.last_page_h))
            .unwrap_or((760.0, 600.0));
        let params = self.layout_params_snapshot(col_w);
        let mut measurer = GpuiMeasurer {
            ts: window.text_system(),
            font: make_gpui_font(&self.resolved_font, self.settings.font.weight),
            font_size: px(self.settings.font.size_px),
            color: hex_to_hsla(&self.settings.theme.active_colors().text),
        };
        let last_start = find_last_page_start(&doc.text, page_h, &params, &mut measurer);
        self.history.reset_to_offset(last_start);
    }

    fn adjust_font_size(&mut self, delta: f32) {
        self.settings.font.size_px = (self.settings.font.size_px + delta).clamp(12.0, 60.0);
        // Preserve current sentence anchor across font change.
        let keep = self.history.current_start();
        self.history.reset_to_offset(keep);
    }

    fn run_m1_bench(&self, window: &Window) {
        let Some(doc) = &self.doc else {
            return;
        };
        let startup_ms = self.start_instant.elapsed().as_secs_f64() * 1000.0;
        let (col_w, page_h) = self
            .cache
            .lock()
            .map(|g| (g.last_col_w, g.last_page_h))
            .unwrap_or((760.0, 600.0));
        let params = self.layout_params_snapshot(col_w);
        let mut measurer = GpuiMeasurer {
            ts: window.text_system(),
            font: make_gpui_font(&self.resolved_font, self.settings.font.weight),
            font_size: px(self.settings.font.size_px),
            color: hex_to_hsla(&self.settings.theme.active_colors().text),
        };

        let mut miss_ms = Vec::with_capacity(100);
        let mut starts = vec![0usize];
        let mut page_cache: HashMap<usize, PageSlice> = HashMap::new();
        let mut offset = 0usize;
        for _ in 0..100 {
            let t0 = Instant::now();
            let page = layout_one_page(&doc.text, offset, page_h, &params, &mut measurer);
            miss_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            let eof = page.reached_eof;
            let next = page.end_offset;
            page_cache.insert(offset, page);
            if eof {
                break;
            }
            starts.push(next);
            offset = next;
        }

        let mut hit_ms = Vec::with_capacity(100);
        for &s in starts.iter().rev().take(100) {
            let t0 = Instant::now();
            let _ = page_cache.get(&s);
            hit_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }

        let pct = |samples: &mut [f64], p: f64| -> f64 {
            if samples.is_empty() {
                return 0.0;
            }
            samples.sort_by(f64::total_cmp);
            let idx = ((samples.len() - 1) as f64 * p).round() as usize;
            samples[idx]
        };

        let miss_p50 = pct(&mut miss_ms, 0.50);
        let miss_p95 = pct(&mut miss_ms, 0.95);
        let miss_max = pct(&mut miss_ms, 1.00);
        let hit_p50 = pct(&mut hit_ms, 0.50);
        let hit_p95 = pct(&mut hit_ms, 0.95);
        let hit_max = pct(&mut hit_ms, 1.00);

        let data_dir = store::resolve_data_dir(
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .as_deref(),
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .as_deref(),
        );
        let report = format!(
            "=== k-viewer M1 Benchmark Report ===\n\
             title: {}\n\
             data_dir: {}\n\
             raw_bytes: {}\n\
             utf8_bytes: {}\n\
             encoding: {}\n\
             sparse_index_entries: {}\n\
             scale_factor: {:.2}\n\
             startup_to_first_body_ms: {:.2}\n\
             miss_samples: {}\n\
             miss_p50_ms: {:.3}\n\
             miss_p95_ms: {:.3}\n\
             miss_max_ms: {:.3}\n\
             hit_samples: {}\n\
             hit_p50_ms: {:.3}\n\
             hit_p95_ms: {:.3}\n\
             hit_max_ms: {:.3}\n",
            doc.title,
            data_dir.display(),
            doc.raw_len,
            doc.text.len(),
            doc.encoding.label(),
            doc.line_index.len(),
            window.scale_factor(),
            startup_ms,
            miss_ms.len(),
            miss_p50,
            miss_p95,
            miss_max,
            hit_ms.len(),
            hit_p50,
            hit_p95,
            hit_max,
        );
        print!("{report}");
        if let Some(path) = &self.bench_report {
            let _ = std::fs::write(path, &report);
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;

        match (ctrl, shift, key) {
            (true, false, "o") => self.prompt_open_file(cx),
            (true, false, "home") => self.go_home(),
            (true, false, "end") => self.go_end(window),
            (true, false, "=") | (true, true, "+") | (true, false, "+") => {
                self.adjust_font_size(1.0)
            }
            (true, false, "-") => self.adjust_font_size(-1.0),
            (true, false, "0") => {
                self.settings.font.size_px = 20.0;
                let keep = self.history.current_start();
                self.history.reset_to_offset(keep);
            }
            (false, false, "right") | (false, false, "pagedown") | (false, false, "down") => {
                self.next_page()
            }
            (false, false, "left") | (false, false, "pageup") | (false, false, "up") => {
                self.prev_page()
            }
            (false, false, "space") => self.next_page(),
            (false, true, "space") => self.prev_page(),
            (false, false, "escape") => {
                self.error_banner = None;
                self.encoding_warning = false;
            }
            _ => return,
        }
        cx.notify();
    }

    fn handle_wheel(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => p.y.as_f32() / 24.0,
        };
        if dy.abs() < 0.01 {
            return;
        }
        if ev.modifiers.control {
            self.adjust_font_size(if dy > 0.0 { 1.0 } else { -1.0 });
        } else if dy < 0.0 {
            self.next_page();
        } else {
            self.prev_page();
        }
        cx.notify();
    }

    fn tool_btn(
        &self,
        id: &'static str,
        label: &'static str,
        active: bool,
        colors: &ThemeColors,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let fg = hex_to_hsla(&colors.text);
        let accent = theme_accent(self.settings.theme.preset);
        let bg = if active {
            Hsla { a: 0.16, ..accent }
        } else {
            Hsla { a: 0.0, ..fg }
        };
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .bg(bg)
            .text_color(if active { accent } else { fg })
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }))
            .child(label)
    }
}

impl Render for KViewerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.resolved_font.is_empty() {
            self.ensure_font_resolved(window);
        }
        self.stage_width = window.viewport_size().width.as_f32().max(1.0);

        if self.bench_mode && !self.bench_done {
            self.frame_count += 1;
            if self.frame_count >= 2 {
                self.bench_done = true;
                self.run_m1_bench(window);
                window.defer(cx, |_, cx| cx.quit());
            } else {
                window.request_animation_frame();
            }
        }

        let colors = self.settings.theme.active_colors();
        let bg = hex_to_hsla(&colors.background);
        let bar_bg = theme_bar_bg(self.settings.theme.preset, &colors);
        let ink = hex_to_hsla(&colors.text);
        let heading = hex_to_hsla(&colors.heading);
        let muted = hex_to_hsla(&colors.muted);
        let accent = theme_accent(self.settings.theme.preset);
        let line_color = Hsla { a: 0.14, ..ink };
        let scale_factor = window.scale_factor();

        let has_doc = self.doc.is_some();
        let title_str = self
            .doc
            .as_ref()
            .map(|d| d.title.clone())
            .unwrap_or_else(|| "k-viewer".to_string());
        let current_enc = self.doc.as_ref().map(|d| d.encoding);
        let is_empty_doc = self.doc.as_ref().is_some_and(|d| d.text.is_empty());

        let (end_offset, reached_eof) = self
            .cache
            .lock()
            .map(|g| (g.last_page_end, g.last_reached_eof))
            .unwrap_or((0, true));
        let total_bytes = self.doc.as_ref().map(|d| d.text.len()).unwrap_or(0);
        let progress = PageHistory::progress_percent(total_bytes, end_offset, reached_eof);
        let page_num = self.history.current_page_number();

        let is_batang = self.settings.font.family == "바탕";
        let is_malgun = self.settings.font.family == "맑은 고딕";
        let is_justify = self.settings.view.alignment == TextAlignment::Justify;
        let is_paper = self.settings.theme.preset == ThemePreset::Paper;
        let is_light = self.settings.theme.preset == ThemePreset::Light;
        let is_dark = self.settings.theme.preset == ThemePreset::Dark;

        let body_area = match &self.doc {
            None => div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .p_8()
                .child(
                    div()
                        .w(px(460.0))
                        .p_8()
                        .rounded_xl()
                        .bg(bar_bg)
                        .border_1()
                        .border_color(line_color)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_4()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child("k-viewer"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child("읽던 문장이 바로 열리는 한국어 소설 뷰어"),
                        )
                        .child(
                            div()
                                .id("start-open-btn")
                                .px_5()
                                .py_2()
                                .rounded_md()
                                .bg(accent)
                                .text_color(bar_bg)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.prompt_open_file(cx);
                                }))
                                .child("TXT 파일 열기 (Ctrl+O)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("또는 탐색기에서 TXT 파일을 이 창에 끌어다 놓으세요."),
                        ),
                )
                .into_any_element(),
            Some(doc) if is_empty_doc => div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(muted)
                .child(format!("'{}' — 빈 파일입니다.", doc.title))
                .into_any_element(),
            Some(doc) => {
                let canvas = PageCanvas {
                    doc_id: self.doc_id,
                    text: Arc::clone(&doc.text),
                    start_offset: self.history.current_start(),
                    font_family: self.resolved_font.clone(),
                    font_weight: self.settings.font.weight,
                    font_size_px: self.settings.font.size_px,
                    line_height_mult: self.settings.font.line_height,
                    letter_px: self.settings.font.letter_px,
                    paragraph_em: self.settings.font.paragraph_em,
                    max_column_px: self.settings.view.max_column_px,
                    alignment: self.settings.view.alignment,
                    text_color: ink,
                    cache: Arc::clone(&self.cache),
                };
                div()
                    .id("reading-stage")
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.mouse_down_pos = Some(ev.position);
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseUpEvent, _, cx| {
                            if let Some(down) = this.mouse_down_pos.take() {
                                let dx = ev.position.x.as_f32() - down.x.as_f32();
                                let dy = ev.position.y.as_f32() - down.y.as_f32();
                                if (dx * dx + dy * dy).sqrt() <= CLICK_DRAG_THRESHOLD_PX {
                                    if ev.position.x.as_f32() < this.stage_width * 0.5 {
                                        this.prev_page();
                                    } else {
                                        this.next_page();
                                    }
                                    cx.notify();
                                }
                            }
                        }),
                    )
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                        this.handle_wheel(ev, cx);
                    }))
                    .child(canvas)
                    .into_any_element()
            }
        };

        let mut root = div()
            .id("k-viewer-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_key_down(ev, window, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(first) = paths.0.first() {
                    this.open_path(first, None);
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(bg)
            .text_color(ink)
            // Custom Titlebar (CSD)
            .child(
                div()
                    .h(px(44.0))
                    .w_full()
                    .bg(bar_bg)
                    .border_b_1()
                    .border_color(line_color)
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(accent)
                                    .child("k-viewer"),
                            )
                            .child(self.tool_btn(
                                "open-btn",
                                "열기",
                                false,
                                &colors,
                                |this, _, cx| this.prompt_open_file(cx),
                                cx,
                            ))
                            .when_some(current_enc, |row, enc| {
                                row.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(self.tool_btn(
                                            "enc-utf8",
                                            "UTF-8",
                                            matches!(
                                                enc,
                                                TextEncoding::Utf8 | TextEncoding::Utf8Bom
                                            ),
                                            &colors,
                                            |this, _, _| {
                                                this.reload_with_encoding(TextEncoding::Utf8)
                                            },
                                            cx,
                                        ))
                                        .child(self.tool_btn(
                                            "enc-cp949",
                                            "CP949",
                                            enc == TextEncoding::Cp949,
                                            &colors,
                                            |this, _, _| {
                                                this.reload_with_encoding(TextEncoding::Cp949)
                                            },
                                            cx,
                                        ))
                                        .child(self.tool_btn(
                                            "enc-u16le",
                                            "UTF-16LE",
                                            enc == TextEncoding::Utf16Le,
                                            &colors,
                                            |this, _, _| {
                                                this.reload_with_encoding(TextEncoding::Utf16Le)
                                            },
                                            cx,
                                        ))
                                        .child(self.tool_btn(
                                            "enc-u16be",
                                            "UTF-16BE",
                                            enc == TextEncoding::Utf16Be,
                                            &colors,
                                            |this, _, _| {
                                                this.reload_with_encoding(TextEncoding::Utf16Be)
                                            },
                                            cx,
                                        )),
                                )
                            }),
                    )
                    // Drag region
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .window_control_area(WindowControlArea::Drag)
                            .child(div().text_sm().text_color(heading).child(title_str)),
                    )
                    // Quick reading controls + CSD buttons
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h_full()
                            .gap_1()
                            .child(self.tool_btn(
                                "font-batang",
                                "바탕",
                                is_batang,
                                &colors,
                                |this, window, _| {
                                    this.settings.font.family = "바탕".into();
                                    this.ensure_font_resolved(window);
                                },
                                cx,
                            ))
                            .child(self.tool_btn(
                                "font-malgun",
                                "맑은 고딕",
                                is_malgun,
                                &colors,
                                |this, window, _| {
                                    this.settings.font.family = "맑은 고딕".into();
                                    this.ensure_font_resolved(window);
                                },
                                cx,
                            ))
                            .child(self.tool_btn(
                                "sz-dec",
                                "−",
                                false,
                                &colors,
                                |this, _, _| this.adjust_font_size(-1.0),
                                cx,
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{:.0}", self.settings.font.size_px)),
                            )
                            .child(self.tool_btn(
                                "sz-inc",
                                "+",
                                false,
                                &colors,
                                |this, _, _| this.adjust_font_size(1.0),
                                cx,
                            ))
                            .child(self.tool_btn(
                                "align-left",
                                "왼쪽",
                                !is_justify,
                                &colors,
                                |this, _, _| this.settings.view.alignment = TextAlignment::Left,
                                cx,
                            ))
                            .child(self.tool_btn(
                                "align-justify",
                                "양쪽",
                                is_justify,
                                &colors,
                                |this, _, _| this.settings.view.alignment = TextAlignment::Justify,
                                cx,
                            ))
                            .child(self.tool_btn(
                                "theme-paper",
                                "종이",
                                is_paper,
                                &colors,
                                |this, _, _| this.settings.theme.preset = ThemePreset::Paper,
                                cx,
                            ))
                            .child(self.tool_btn(
                                "theme-light",
                                "밝게",
                                is_light,
                                &colors,
                                |this, _, _| this.settings.theme.preset = ThemePreset::Light,
                                cx,
                            ))
                            .child(self.tool_btn(
                                "theme-dark",
                                "어둡게",
                                is_dark,
                                &colors,
                                |this, _, _| this.settings.theme.preset = ThemePreset::Dark,
                                cx,
                            ))
                            .child(
                                div()
                                    .id("csd-min")
                                    .w(px(40.0))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .window_control_area(WindowControlArea::Min)
                                    .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                    .on_click(|_, window, _| window.minimize_window())
                                    .child("—"),
                            )
                            .child(
                                div()
                                    .id("csd-max")
                                    .w(px(40.0))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .window_control_area(WindowControlArea::Max)
                                    .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                    .on_click(|_, window, _| window.zoom_window())
                                    .child("□"),
                            )
                            .child(
                                div()
                                    .id("csd-close")
                                    .w(px(40.0))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .window_control_area(WindowControlArea::Close)
                                    .hover(|s| {
                                        s.bg(hex_to_hsla("#C42B1C"))
                                            .text_color(hex_to_hsla("#FFFFFF"))
                                    })
                                    .on_click(|_, _, cx| cx.quit())
                                    .child("×"),
                            ),
                    ),
            );

        if let Some(err) = self.error_banner.clone() {
            root = root.child(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .bg(hex_to_hsla("#7F1D1D"))
                    .text_color(hex_to_hsla("#FEF2F2"))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(err)
                    .child(
                        div()
                            .id("err-dismiss")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.error_banner = None;
                                cx.notify();
                            }))
                            .child("닫기"),
                    ),
            );
        }

        if self.encoding_warning {
            root = root.child(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .bg(bar_bg)
                    .border_b_1()
                    .border_color(accent)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(heading)
                    .child("인코딩 자동 판별이 확실하지 않거나 대체 문자가 있습니다. 상단 인코딩 버튼으로 변경해 보세요.")
                    .child(
                        div()
                            .id("enc-warn-dismiss")
                            .cursor_pointer()
                            .text_color(accent)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.encoding_warning = false;
                                cx.notify();
                            }))
                            .child("닫기"),
                    ),
            );
        }

        root.child(body_area)
            // Bottom Status Bar
            .child(
                div()
                    .h(px(40.0))
                    .w_full()
                    .bg(bar_bg)
                    .border_t_1()
                    .border_color(line_color)
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.tool_btn(
                                "prev-btn",
                                "◀ 이전",
                                false,
                                &colors,
                                |this, _, _| this.prev_page(),
                                cx,
                            ))
                            .child(self.tool_btn(
                                "next-btn",
                                "다음 ▶",
                                false,
                                &colors,
                                |this, _, _| this.next_page(),
                                cx,
                            ))
                            .child(if has_doc {
                                if reached_eof && !is_empty_doc {
                                    format!("{page_num}쪽 (끝)")
                                } else {
                                    format!("{page_num}쪽")
                                }
                            } else {
                                "열린 문서 없음".to_string()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(accent)
                                    .child(format!("{progress:.1}%")),
                            )
                            .child(
                                current_enc
                                    .map(|e| e.label().to_string())
                                    .unwrap_or_else(|| "-".to_string()),
                            )
                            .child(format!("배율 {:.0}%", scale_factor * 100.0)),
                    ),
            )
    }
}

trait WhenSomeExt: Sized {
    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        match opt {
            Some(v) => f(self, v),
            None => self,
        }
    }
}

impl<E: IntoElement> WhenSomeExt for E {}

fn main() {
    let start_instant = Instant::now();
    let cli = parse_args();

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1080.0), px(820.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(SharedString::from("k-viewer")),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        let initial_path = cli.file_path.clone();
        let bench = cli.bench;
        let report = cli.report_path.clone();
        cx.open_window(options, move |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            let view: Entity<KViewerApp> =
                cx.new(|_| KViewerApp::new(focus, initial_path, bench, report, start_instant));
            view
        })
        .detach();
    });
}
