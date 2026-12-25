//! k-viewer M0 technical verification binary (Windows GPUI 0.3.0 + DirectWrite + D3D11).

use formats::load_utf8_txt;
use gpui::{
    App, AppContext, Bounds, Context, Element, ElementId, Entity, Font, FontWeight,
    GlobalElementId, Hsla, InspectorElementId, InteractiveElement, IntoElement, LayoutId,
    ParentElement, Pixels, Render, RenderImage, Rgba, SharedString, StatefulInteractiveElement,
    Style, Styled, TextAlign, TextRun, TitlebarOptions, Window, WindowBounds, WindowControlArea,
    WindowOptions, WindowTextSystem, div, font, img, point, px, size,
};
use image::{Frame, RgbaImage};
use layout::{LaidOutLine, LayoutParams, TextMeasurer, layout_text};
use reader_core::{
    ChromeMode, FontSettings, Settings, TextAlignment, ThemeColors, ThemePreset, ViewMode,
    WrapPolicy, parse_hex_color,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

const SAMPLE_FALLBACK_TEXT: &str = "\
제1화 비 오는 정류장

“그는 ‘괜찮아요?’라고 물었다.”
첫차에서 내린 사람은 나뿐이었다. 겹받침: 닭·삶·뷁힣, 옛한글: ㆍㅿㆁ, 한자: 漢字(漢文), 영문: ABC 123, 괄호: (소괄호) [대괄호] 「겹낫표」 『이중낫표』, 이모지: 👨‍👩‍👧‍👦 📚 ☔.

긴 문단 양쪽 정렬 검증: 바람이 불 때마다 젖은 수국 잎에서 빗방울이 굴러떨어졌고, 낮은 돌담을 따라 걷는 동안 신발 끝이 차갑게 젖었다. 멀리 강 건너에서 첫 기차 소리가 낮게 울렸으며, 골목 모퉁이 이발소의 기울어진 간판은 십오 년 전과 똑같은 자리에 걸려 있었다.
https://example.com/very/long/url/without/spaces/for/grapheme-boundary-wrapping-check/0123456789abcdef
끝.";

const T14_STRIP_SAMPLE: &str =
    "“그는 ‘괜찮아요?’라고 물었다.” 닭·삶·뷁힣 ㆍㅿㆁ 漢字 ABC 123 👨‍👩‍👧‍👦 (괄호)";

#[derive(Debug, Clone)]
struct CliArgs {
    file_path: Option<PathBuf>,
    m0_check: bool,
    m0_report: Option<PathBuf>,
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args_os().skip(1);
    let mut file_path = None;
    let mut m0_check = false;
    let mut m0_report = None;
    while let Some(arg) = args.next() {
        if arg == "--m0-check" {
            m0_check = true;
        } else if arg == "--m0-report" {
            m0_report = args.next().map(PathBuf::from);
        } else if file_path.is_none() {
            file_path = Some(PathBuf::from(arg));
        }
    }
    CliArgs {
        file_path,
        m0_check,
        m0_report,
    }
}

fn hex_to_hsla(hex: &str) -> Hsla {
    let (r, g, b) = parse_hex_color(hex).unwrap_or((0x41, 0x3B, 0x30));
    let rgba = Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    };
    rgba.into()
}

/// Resolve Korean or English font family names against DirectWrite's enumerated list.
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

/// Create a clean procedural landscape illustration in BGRA format for M0 image rendering check.
fn build_m0_illustration() -> Arc<RenderImage> {
    let w = 280u32;
    let h = 112u32;
    let mut img_buf = RgbaImage::new(w, h);
    for y in 0..h {
        let ty = y as f32 / h as f32;
        for x in 0..w {
            let tx = x as f32 / w as f32;
            // Warm sky gradient
            let mut r = 232.0 - ty * 26.0;
            let mut g = 224.0 - ty * 24.0;
            let mut b = 204.0 - ty * 28.0;

            // Soft sun disc
            let dx = x as f32 - 214.0;
            let dy = y as f32 - 34.0;
            if dx * dx + dy * dy <= 16.0 * 16.0 {
                r = 204.0;
                g = 142.0;
                b = 92.0;
            }

            // Layered misty hills (written directly as BGRA for GPUI RenderImage)
            let hill1 = 76.0 - 20.0 * (tx * 3.8).sin().abs() - 10.0 * (tx * 9.0 + 0.5).cos();
            let hill2 = 88.0 - 18.0 * (tx * 4.5 + 1.1).sin().abs();
            let hill3 = 98.0 - 12.0 * (tx * 6.0 + 2.2).cos().abs();
            if y as f32 > hill1 {
                r = 160.0;
                g = 180.0;
                b = 172.0;
            }
            if y as f32 > hill2 {
                r = 104.0;
                g = 140.0;
                b = 130.0;
            }
            if y as f32 > hill3 {
                r = 45.0;
                g = 106.0;
                b = 94.0;
            }

            // GPUI RenderImage expects BGRA channel order
            img_buf.put_pixel(x, y, image::Rgba([b as u8, g as u8, r as u8, 255]));
        }
    }
    Arc::new(RenderImage::new([Frame::new(img_buf)]))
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

struct CanvasPrepaint {
    lines: Vec<LaidOutLine>,
    font: Font,
    font_size: Pixels,
    color: Hsla,
    letter_px: f32,
    max_justify_delta_px: f32,
    justified_line_count: usize,
    total_height: f32,
}

struct NovelCanvas {
    text: Arc<str>,
    font_family: String,
    font_weight: u16,
    font_size_px: f32,
    line_height_mult: f32,
    letter_px: f32,
    paragraph_em: f32,
    alignment: TextAlignment,
    wrap: WrapPolicy,
    text_color: Hsla,
    on_metrics: Arc<dyn Fn(f32, usize, usize, f32)>,
}

impl Element for NovelCanvas {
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
        style.size.height = px(480.0).into();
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
        let col_w = bounds.size.width.as_f32().max(120.0);
        let font_size = px(self.font_size_px);
        let line_h = (self.font_size_px * self.line_height_mult).round();
        let gpui_font = make_gpui_font(&self.font_family, self.font_weight);

        let params = LayoutParams {
            column_width: col_w,
            line_height: line_h,
            letter_px: self.letter_px,
            paragraph_gap_px: (self.font_size_px * self.paragraph_em).round(),
            indent_px: 0.0,
            alignment: self.alignment,
            wrap: self.wrap,
        };

        let mut measurer = GpuiMeasurer {
            ts: window.text_system(),
            font: gpui_font.clone(),
            font_size,
            color: self.text_color,
        };
        let lines = layout_text(&self.text, &params, &mut measurer);

        let mut max_delta = 0.0f32;
        let mut justified_count = 0usize;
        for line in &lines {
            if line.justified {
                justified_count += 1;
                let delta = (line.right_edge() - col_w).abs();
                if delta > max_delta {
                    max_delta = delta;
                }
            }
        }
        let total_height = lines.last().map(|l| l.y + l.height).unwrap_or(0.0);
        (self.on_metrics)(max_delta, justified_count, lines.len(), col_w);

        CanvasPrepaint {
            lines,
            font: gpui_font,
            font_size,
            color: self.text_color,
            letter_px: self.letter_px,
            max_justify_delta_px: max_delta,
            justified_line_count: justified_count,
            total_height,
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
        let _ = (
            prepaint.max_justify_delta_px,
            prepaint.justified_line_count,
            prepaint.total_height,
        );
        let origin_x = bounds.origin.x.as_f32();
        let origin_y = bounds.origin.y.as_f32();
        let max_y = origin_y + bounds.size.height.as_f32();

        for line in &prepaint.lines {
            let ly = origin_y + line.y;
            if ly > max_y {
                break;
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
                        point(px(origin_x + seg.x), px(ly)),
                        px(line.height),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                } else {
                    let mut gx = origin_x + seg.x;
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

struct MetricsState {
    max_justify_delta: f32,
    justified_lines: usize,
    total_lines: usize,
    col_width: f32,
}

struct KViewerM0 {
    title: String,
    text: Arc<str>,
    settings: Settings,
    resolved_font: String,
    font_exact_match: bool,
    available_font_count: usize,
    illustration: Arc<RenderImage>,
    metrics: Arc<std::sync::Mutex<MetricsState>>,
    m0_check: bool,
    m0_report: Option<PathBuf>,
    start_instant: Instant,
    frame_count: usize,
    reported: bool,
}

impl KViewerM0 {
    fn new(
        title: String,
        text: String,
        m0_check: bool,
        m0_report: Option<PathBuf>,
        start_instant: Instant,
    ) -> Self {
        let mut settings = Settings::default();
        // Start in justify mode during M0 check so justification alignment is actively verified.
        if m0_check {
            settings.view.alignment = TextAlignment::Justify;
            settings.font.letter_px = 0.0;
        }
        Self {
            title,
            text: Arc::from(text),
            settings,
            resolved_font: String::new(),
            font_exact_match: false,
            available_font_count: 0,
            illustration: build_m0_illustration(),
            metrics: Arc::new(std::sync::Mutex::new(MetricsState {
                max_justify_delta: 0.0,
                justified_lines: 0,
                total_lines: 0,
                col_width: 0.0,
            })),
            m0_check,
            m0_report,
            start_instant,
            frame_count: 0,
            reported: false,
        }
    }

    fn ensure_fonts_resolved(&mut self, window: &Window) {
        let available = window.text_system().all_font_names();
        self.available_font_count = available.len();
        let (resolved, exact) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
        self.font_exact_match = exact;
    }

    fn write_m0_report(&self, scale_factor: f32, window: &Window) {
        let available = window.text_system().all_font_names();
        let (batang_res, batang_exact) = resolve_korean_font_name("바탕", &available);
        let (malgun_res, malgun_exact) = resolve_korean_font_name("맑은 고딕", &available);
        let m = self.metrics.lock().expect("metrics lock");
        let elapsed_ms = self.start_instant.elapsed().as_secs_f64() * 1000.0;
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
            "=== k-viewer M0 Verification Report ===\n\
             title: {}\n\
             data_dir: {}\n\
             elapsed_to_frame_{}_ms: {:.2}\n\
             scale_factor: {:.2}\n\
             available_fonts: {}\n\
             font_batang: {} (exact_match={})\n\
             font_malgun: {} (exact_match={})\n\
             alignment: {:?}\n\
             letter_px: {:.2}\n\
             column_width_px: {:.1}\n\
             total_lines: {}\n\
             justified_lines: {}\n\
             max_justify_right_edge_delta_px: {:.3}\n\
             renderer: gpui 0.3.0 / gpui_platform_windows (d3d11 + DirectWrite)\n",
            self.title,
            data_dir.display(),
            self.frame_count,
            elapsed_ms,
            scale_factor,
            available.len(),
            batang_res,
            batang_exact,
            malgun_res,
            malgun_exact,
            self.settings.view.alignment,
            self.settings.font.letter_px,
            m.col_width,
            m.total_lines,
            m.justified_lines,
            m.max_justify_delta,
        );
        print!("{report}");
        if let Some(path) = &self.m0_report {
            let _ = std::fs::write(path, &report);
        }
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
        let accent = hex_to_hsla("#276C60");
        let bg = if active {
            Hsla { a: 0.14, ..accent }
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
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }))
            .child(label)
    }
}

impl Render for KViewerM0 {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.resolved_font.is_empty() {
            self.ensure_fonts_resolved(window);
        }

        let colors = self.settings.theme.active_colors();
        let bg = hex_to_hsla(&colors.background);
        let bar_bg = match self.settings.theme.preset {
            ThemePreset::Paper => hex_to_hsla("#FAF8F2"),
            ThemePreset::Light => hex_to_hsla("#FFFFFF"),
            ThemePreset::Dark => hex_to_hsla("#292C30"),
            ThemePreset::Custom => hex_to_hsla(&colors.background),
        };
        let ink = hex_to_hsla(&colors.text);
        let heading = hex_to_hsla(&colors.heading);
        let muted = hex_to_hsla(&colors.muted);
        let line_color = Hsla { a: 0.14, ..ink };
        let scale_factor = window.scale_factor();

        let _ = (
            ChromeMode::Normal,
            ViewMode::Single,
            FontSettings::default().indent_em,
        );

        // In --m0-check mode, let 2 frames render so layout metrics settle, then print report & quit.
        self.frame_count += 1;
        if self.m0_check && !self.reported {
            if self.frame_count >= 2 {
                self.reported = true;
                self.write_m0_report(scale_factor, window);
                window.defer(cx, |_, cx| {
                    cx.quit();
                });
            } else {
                window.request_animation_frame();
            }
        }

        let metrics_arc = Arc::clone(&self.metrics);
        let canvas = NovelCanvas {
            text: Arc::clone(&self.text),
            font_family: self.resolved_font.clone(),
            font_weight: self.settings.font.weight,
            font_size_px: self.settings.font.size_px,
            line_height_mult: self.settings.font.line_height,
            letter_px: self.settings.font.letter_px,
            paragraph_em: self.settings.font.paragraph_em,
            alignment: self.settings.view.alignment,
            wrap: self.settings.font.wrap,
            text_color: ink,
            on_metrics: Arc::new(move |max_d, j_lines, t_lines, cw| {
                if let Ok(mut g) = metrics_arc.lock() {
                    g.max_justify_delta = max_d;
                    g.justified_lines = j_lines;
                    g.total_lines = t_lines;
                    g.col_width = cw;
                }
            }),
        };

        let metrics_snapshot = self
            .metrics
            .lock()
            .map(|m| (m.max_justify_delta, m.justified_lines, m.total_lines))
            .unwrap_or((0.0, 0, 0));

        let title_str = self.title.clone();
        let resolved_info = format!(
            "글꼴: {} ({}) · 배율 {:.0}% · 정렬 오차 {:.2}px ({}/{})",
            self.resolved_font,
            if self.font_exact_match {
                "정확"
            } else {
                "대체"
            },
            scale_factor * 100.0,
            metrics_snapshot.0,
            metrics_snapshot.1,
            metrics_snapshot.2
        );

        let is_batang = self.settings.font.family == "바탕";
        let is_malgun = self.settings.font.family == "맑은 고딕";
        let is_justify = self.settings.view.alignment == TextAlignment::Justify;
        let is_paper = self.settings.theme.preset == ThemePreset::Paper;
        let is_light = self.settings.theme.preset == ThemePreset::Light;
        let is_dark = self.settings.theme.preset == ThemePreset::Dark;
        let sz = self.settings.font.size_px;
        let ls = self.settings.font.letter_px;

        div()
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
                                    .text_color(hex_to_hsla("#276C60"))
                                    .child("k-viewer"),
                            )
                            .child(div().text_xs().text_color(muted).child("M0 기술 검증")),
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
                    // Windows CSD controls
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h_full()
                            .child(
                                div()
                                    .id("csd-min")
                                    .w(px(44.0))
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
                                    .w(px(44.0))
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
                                    .w(px(44.0))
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
            )
            // Verification toolbar
            .child(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .bg(bar_bg)
                    .border_b_1()
                    .border_color(line_color)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(self.tool_btn(
                        "font-batang",
                        "바탕",
                        is_batang,
                        &colors,
                        |this, window, _| {
                            this.settings.font.family = "바탕".into();
                            this.ensure_fonts_resolved(window);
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
                            this.ensure_fonts_resolved(window);
                        },
                        cx,
                    ))
                    .child(self.tool_btn(
                        "sz-16",
                        "16px",
                        (sz - 16.0).abs() < 0.1,
                        &colors,
                        |this, _, _| this.settings.font.size_px = 16.0,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "sz-20",
                        "20px",
                        (sz - 20.0).abs() < 0.1,
                        &colors,
                        |this, _, _| this.settings.font.size_px = 20.0,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "sz-28",
                        "28px",
                        (sz - 28.0).abs() < 0.1,
                        &colors,
                        |this, _, _| this.settings.font.size_px = 28.0,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "ls-0",
                        "자간 0",
                        ls.abs() < 0.05,
                        &colors,
                        |this, _, _| this.settings.font.letter_px = 0.0,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "ls-15",
                        "자간 +1.5",
                        (ls - 1.5).abs() < 0.05,
                        &colors,
                        |this, _, _| this.settings.font.letter_px = 1.5,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "ls-m05",
                        "자간 -0.5",
                        (ls + 0.5).abs() < 0.05,
                        &colors,
                        |this, _, _| this.settings.font.letter_px = -0.5,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "align-left",
                        "왼쪽 정렬",
                        !is_justify,
                        &colors,
                        |this, _, _| this.settings.view.alignment = TextAlignment::Left,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "align-justify",
                        "양쪽 정렬",
                        is_justify,
                        &colors,
                        |this, _, _| this.settings.view.alignment = TextAlignment::Justify,
                        cx,
                    ))
                    .child(self.tool_btn(
                        "theme-paper",
                        "종이색",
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
                    )),
            )
            // Main reading body + illustration
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .px_8()
                    .py_5()
                    .gap_4()
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(760.0))
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(canvas)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_4()
                                    .child(
                                        img(Arc::clone(&self.illustration))
                                            .w(px(280.0))
                                            .h(px(112.0))
                                            .rounded_md(),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(heading)
                                                    .child("T14 3테마 한글 가독성 비교"),
                                            )
                                            .child(render_theme_strip(
                                                "밝게",
                                                &ThemeColors::light(),
                                            ))
                                            .child(render_theme_strip(
                                                "종이색",
                                                &ThemeColors::paper(),
                                            ))
                                            .child(render_theme_strip(
                                                "어둡게",
                                                &ThemeColors::dark(),
                                            )),
                                    ),
                            ),
                    ),
            )
            // Bottom status bar
            .child(
                div()
                    .h(px(36.0))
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
                    .child(resolved_info)
                    .child(format!("설치 글꼴 {}종 · d3d11", self.available_font_count)),
            )
    }
}

fn render_theme_strip(label: &'static str, colors: &ThemeColors) -> impl IntoElement {
    div()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(hex_to_hsla(&colors.background))
        .text_color(hex_to_hsla(&colors.text))
        .border_1()
        .border_color(Hsla {
            a: 0.14,
            ..hex_to_hsla(&colors.text)
        })
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .child(
            div()
                .w(px(40.0))
                .text_color(hex_to_hsla(&colors.muted))
                .child(label),
        )
        .child(T14_STRIP_SAMPLE)
}

fn load_initial_content(path: Option<&Path>) -> (String, String) {
    if let Some(p) = path
        && let Ok(section) = load_utf8_txt(p)
    {
        return (section.title, section.text);
    }
    (
        "한글 소설.txt (내장 표본)".to_string(),
        SAMPLE_FALLBACK_TEXT.to_string(),
    )
}

fn main() {
    let start_instant = Instant::now();
    let cli = parse_args();
    let (title, text) = load_initial_content(cli.file_path.as_deref());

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
        let title = title.clone();
        let text = text.clone();
        let m0_check = cli.m0_check;
        let m0_report = cli.m0_report.clone();
        cx.open_window(options, move |_window, cx| {
            let view: Entity<KViewerM0> =
                cx.new(|_| KViewerM0::new(title, text, m0_check, m0_report, start_instant));
            view
        })
        .detach();
    });
}
