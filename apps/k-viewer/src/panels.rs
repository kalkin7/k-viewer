//! Overlay Left Panel (`폴더`/`최근`/`목차`) and Overlay Right Settings Panel (`서체·보기`/`색상`/`조작·문서`).
//! Both panels float over the reading stage without reflowing body text (D8 / T23).

use crate::{KViewerApp, LeftPanelTab, SettingsTab, hex_to_hsla, theme_accent, theme_bar_bg};
use gpui::{
    Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use reader_core::{
    MouseZoneAction, TextAlignment, ThemeColors, ThemePreset, ViewMode, WrapPolicy,
    wcag_contrast_ratio,
};

fn small_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    active: bool,
    ink: Hsla,
    accent: Hsla,
    on_click: impl Fn(&mut KViewerApp, &mut gpui::Window, &mut Context<KViewerApp>) + 'static,
    cx: &mut Context<KViewerApp>,
) -> impl IntoElement {
    let bg = if active {
        Hsla { a: 0.16, ..accent }
    } else {
        Hsla { a: 0.0, ..ink }
    };
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .bg(bg)
        .text_color(if active { accent } else { ink })
        .text_xs()
        .cursor_pointer()
        .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
        .on_click(cx.listener(move |this, _, w, cx| {
            on_click(this, w, cx);
            cx.notify();
        }))
        .child(label.into())
}

fn zone_label(z: MouseZoneAction) -> &'static str {
    match z {
        MouseZoneAction::PrevScreen => "이전 화면",
        MouseZoneAction::NextScreen => "다음 화면",
        MouseZoneAction::ToggleTools => "도구 표시 전환",
        MouseZoneAction::None => "동작 없음",
    }
}

pub fn render_left_panel(app: &KViewerApp, cx: &mut Context<KViewerApp>) -> impl IntoElement {
    let colors = app.settings.theme.active_colors();
    let bar_bg = theme_bar_bg(app.settings.theme.preset, &colors);
    let bg = hex_to_hsla(&colors.background);
    let ink = hex_to_hsla(&colors.text);
    let heading = hex_to_hsla(&colors.heading);
    let muted = hex_to_hsla(&colors.muted);
    let accent = theme_accent(app.settings.theme.preset);
    let line = Hsla { a: 0.14, ..ink };

    let body = match app.left_tab {
        LeftPanelTab::Folder => {
            let mut col = div().flex().flex_col().gap_1();
            if let Some(dir) = &app.current_folder {
                col = col.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(line)
                        .text_xs()
                        .text_color(muted)
                        .child(dir.display().to_string()),
                );
                if app.folder_entries.is_empty() {
                    col = col.child(
                        div()
                            .p_2()
                            .text_xs()
                            .text_color(muted)
                            .child("표시할 TXT 파일이나 하위 폴더가 없습니다."),
                    );
                } else {
                    for (idx, entry) in app.folder_entries.iter().enumerate() {
                        let path = entry.path.clone();
                        let is_dir = entry.is_dir;
                        let label = if is_dir {
                            format!("[폴더] {}", entry.name)
                        } else {
                            entry.name.clone()
                        };
                        col = col.child(
                            div()
                                .id(("fentry", idx))
                                .px_2()
                                .py_2()
                                .rounded_md()
                                .cursor_pointer()
                                .text_xs()
                                .text_color(if is_dir { accent } else { ink })
                                .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_dir {
                                        this.open_folder(path.clone());
                                    } else {
                                        this.open_or_focus_tab(&path, None);
                                        this.left_panel_open = false;
                                    }
                                    cx.notify();
                                }))
                                .child(label),
                        );
                    }
                }
            } else {
                col = col
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("열린 폴더가 없습니다."),
                    )
                    .child(small_btn(
                        "lp-open-folder",
                        "폴더 열기 (Ctrl+Shift+O)",
                        true,
                        ink,
                        accent,
                        |this, _, cx| this.prompt_open_folder(cx),
                        cx,
                    ));
            }
            col
        }
        LeftPanelTab::Recent => {
            let mut col = div().flex().flex_col().gap_2();
            col = col.child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(format!("최근 파일 ({})", app.recent_files.len())),
            );
            if app.recent_files.is_empty() {
                col = col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("최근 연 파일이 없습니다."),
                );
            } else {
                for (i, f) in app.recent_files.iter().enumerate() {
                    let path = std::path::PathBuf::from(&f.path);
                    let book_id = f.book_id;
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .rounded_md()
                            .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                            .child(
                                div()
                                    .id(("rf-open", i))
                                    .flex_1()
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .flex()
                                    .flex_col()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_or_focus_tab(&path, None);
                                        this.left_panel_open = false;
                                        cx.notify();
                                    }))
                                    .child(div().text_xs().text_color(ink).child(f.title.clone()))
                                    .child(div().text_xs().text_color(muted).child(f.path.clone())),
                            )
                            .child(small_btn(
                                ("rf-del", i),
                                "×",
                                false,
                                muted,
                                accent,
                                move |this, _, _| this.remove_recent_file(book_id),
                                cx,
                            )),
                    );
                }
            }

            col = col.child(
                div()
                    .mt_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(format!("최근 폴더 ({})", app.recent_folders.len())),
            );
            if app.recent_folders.is_empty() {
                col = col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("최근 연 폴더가 없습니다."),
                );
            } else {
                for (i, d) in app.recent_folders.iter().enumerate() {
                    let path = std::path::PathBuf::from(&d.path);
                    let pstr = d.path.clone();
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .rounded_md()
                            .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                            .child(
                                div()
                                    .id(("rd-open", i))
                                    .flex_1()
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .flex()
                                    .flex_col()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_folder(path.clone());
                                        this.left_tab = LeftPanelTab::Folder;
                                        cx.notify();
                                    }))
                                    .child(div().text_xs().text_color(ink).child(d.name.clone()))
                                    .child(div().text_xs().text_color(muted).child(d.path.clone())),
                            )
                            .child(small_btn(
                                ("rd-del", i),
                                "×",
                                false,
                                muted,
                                accent,
                                move |this, _, _| this.remove_recent_folder(&pstr),
                                cx,
                            )),
                    );
                }
            }
            col
        }
        LeftPanelTab::Toc => div()
            .text_xs()
            .text_color(muted)
            .child("TXT 회차 자동 인식과 EPUB 목차는 후속 단계(M3/M5)에서 연결됩니다."),
    };

    div()
        .id("overlay-left-panel")
        .absolute()
        .top(px(app.top_chrome_height()))
        .bottom_0()
        .left_0()
        .w(px(340.0))
        .bg(bar_bg)
        .border_r_1()
        .border_color(line)
        .flex()
        .flex_col()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(line)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("탐색"),
                )
                .child(small_btn(
                    "lp-close",
                    "×",
                    false,
                    ink,
                    accent,
                    |this, _, _| this.left_panel_open = false,
                    cx,
                )),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(line)
                .flex()
                .gap_1()
                .child(small_btn(
                    "lt-folder",
                    "폴더",
                    app.left_tab == LeftPanelTab::Folder,
                    ink,
                    accent,
                    |this, _, _| this.left_tab = LeftPanelTab::Folder,
                    cx,
                ))
                .child(small_btn(
                    "lt-recent",
                    "최근",
                    app.left_tab == LeftPanelTab::Recent,
                    ink,
                    accent,
                    |this, _, _| this.left_tab = LeftPanelTab::Recent,
                    cx,
                ))
                .child(small_btn(
                    "lt-toc",
                    "목차",
                    app.left_tab == LeftPanelTab::Toc,
                    ink,
                    accent,
                    |this, _, _| this.left_tab = LeftPanelTab::Toc,
                    cx,
                )),
        )
        .child(
            div()
                .id("lp-body")
                .flex_1()
                .overflow_y_scroll()
                .p_3()
                .child(body),
        )
}

pub fn render_settings_panel(app: &KViewerApp, cx: &mut Context<KViewerApp>) -> impl IntoElement {
    let colors = app.settings.theme.active_colors();
    let bar_bg = theme_bar_bg(app.settings.theme.preset, &colors);
    let bg = hex_to_hsla(&colors.background);
    let ink = hex_to_hsla(&colors.text);
    let heading = hex_to_hsla(&colors.heading);
    let muted = hex_to_hsla(&colors.muted);
    let accent = theme_accent(app.settings.theme.preset);
    let line = Hsla { a: 0.14, ..ink };

    let body = match app.settings_tab {
        SettingsTab::Typo => {
            let f = &app.settings.font;
            let v = &app.settings.view;
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(line)
                        .text_xs()
                        .text_color(ink)
                        .child("가나다라마바사 · “괜찮아요?” 漢字 ABC 123"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("보기 방식"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "st-m-single",
                                    "한 쪽",
                                    v.mode == ViewMode::Single,
                                    ink,
                                    accent,
                                    |this, _, _| this.set_view_mode(ViewMode::Single),
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-m-spread",
                                    "두 쪽",
                                    v.mode == ViewMode::Spread,
                                    ink,
                                    accent,
                                    |this, _, _| this.set_view_mode(ViewMode::Spread),
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-m-scroll",
                                    "스크롤",
                                    v.mode == ViewMode::Scroll,
                                    ink,
                                    accent,
                                    |this, _, _| this.set_view_mode(ViewMode::Scroll),
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("정렬"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "st-al-left",
                                    "왼쪽 정렬",
                                    v.alignment == TextAlignment::Left,
                                    ink,
                                    accent,
                                    |this, _, _| this.settings.view.alignment = TextAlignment::Left,
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-al-just",
                                    "양쪽 정렬",
                                    v.alignment == TextAlignment::Justify,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.view.alignment = TextAlignment::Justify
                                    },
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("글꼴"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "st-f-batang",
                                    "바탕",
                                    f.family == "바탕",
                                    ink,
                                    accent,
                                    |this, w, _| {
                                        this.settings.font.family = "바탕".into();
                                        this.ensure_font_resolved(w);
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-f-malgun",
                                    "맑은 고딕",
                                    f.family == "맑은 고딕",
                                    ink,
                                    accent,
                                    |this, w, _| {
                                        this.settings.font.family = "맑은 고딕".into();
                                        this.ensure_font_resolved(w);
                                    },
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("줄바꿈"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "st-w-word",
                                    "어절",
                                    f.wrap == WrapPolicy::Word,
                                    ink,
                                    accent,
                                    |this, _, _| this.settings.font.wrap = WrapPolicy::Word,
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-w-graph",
                                    "글자",
                                    f.wrap == WrapPolicy::Grapheme,
                                    ink,
                                    accent,
                                    |this, _, _| this.settings.font.wrap = WrapPolicy::Grapheme,
                                    cx,
                                )),
                        ),
                )
                .child(stepper_row(
                    "글자 크기",
                    format!("{:.0}px", f.size_px),
                    ("sz-", "sz+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| this.adjust_font_size(-1.0),
                    |this, _, _| this.adjust_font_size(1.0),
                    cx,
                ))
                .child(stepper_row(
                    "행간",
                    format!("{:.1}배", f.line_height),
                    ("lh-", "lh+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        this.settings.font.line_height =
                            ((this.settings.font.line_height - 0.1) * 10.0).round() / 10.0;
                        this.settings.font.line_height =
                            this.settings.font.line_height.clamp(1.1, 2.5);
                    },
                    |this, _, _| {
                        this.settings.font.line_height =
                            ((this.settings.font.line_height + 0.1) * 10.0).round() / 10.0;
                        this.settings.font.line_height =
                            this.settings.font.line_height.clamp(1.1, 2.5);
                    },
                    cx,
                ))
                .child(stepper_row(
                    "자간",
                    format!("{:.1}px", f.letter_px),
                    ("ls-", "ls+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        this.settings.font.letter_px =
                            ((this.settings.font.letter_px - 0.2) * 10.0).round() / 10.0;
                        this.settings.font.letter_px =
                            this.settings.font.letter_px.clamp(-1.0, 5.0);
                    },
                    |this, _, _| {
                        this.settings.font.letter_px =
                            ((this.settings.font.letter_px + 0.2) * 10.0).round() / 10.0;
                        this.settings.font.letter_px =
                            this.settings.font.letter_px.clamp(-1.0, 5.0);
                    },
                    cx,
                ))
                .child(stepper_row(
                    "문단 간격",
                    format!("{:.1}em", f.paragraph_em),
                    ("pg-", "pg+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        this.settings.font.paragraph_em =
                            ((this.settings.font.paragraph_em - 0.1) * 10.0).round() / 10.0;
                        this.settings.font.paragraph_em =
                            this.settings.font.paragraph_em.clamp(0.0, 2.0);
                    },
                    |this, _, _| {
                        this.settings.font.paragraph_em =
                            ((this.settings.font.paragraph_em + 0.1) * 10.0).round() / 10.0;
                        this.settings.font.paragraph_em =
                            this.settings.font.paragraph_em.clamp(0.0, 2.0);
                    },
                    cx,
                ))
                .child(stepper_row(
                    "들여쓰기",
                    format!("{:.1}em", f.indent_em),
                    ("in-", "in+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        this.settings.font.indent_em =
                            ((this.settings.font.indent_em - 0.5) * 10.0).round() / 10.0;
                        this.settings.font.indent_em = this.settings.font.indent_em.clamp(0.0, 3.0);
                    },
                    |this, _, _| {
                        this.settings.font.indent_em =
                            ((this.settings.font.indent_em + 0.5) * 10.0).round() / 10.0;
                        this.settings.font.indent_em = this.settings.font.indent_em.clamp(0.0, 3.0);
                    },
                    cx,
                ))
                .child(stepper_row(
                    "좌우 여백",
                    format!("{:.0}px", v.margin_px[1]),
                    ("mx-", "mx+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        let m = (this.settings.view.margin_px[1] - 8.0).clamp(0.0, 120.0);
                        this.settings.view.margin_px[1] = m;
                        this.settings.view.margin_px[3] = m;
                    },
                    |this, _, _| {
                        let m = (this.settings.view.margin_px[1] + 8.0).clamp(0.0, 120.0);
                        this.settings.view.margin_px[1] = m;
                        this.settings.view.margin_px[3] = m;
                    },
                    cx,
                ))
                .child(stepper_row(
                    "열 최대 폭",
                    format!("{:.0}px", v.max_column_px),
                    ("cw-", "cw+"),
                    ink,
                    muted,
                    accent,
                    |this, _, _| {
                        this.settings.view.max_column_px =
                            (this.settings.view.max_column_px - 40.0).clamp(400.0, 1200.0);
                    },
                    |this, _, _| {
                        this.settings.view.max_column_px =
                            (this.settings.view.max_column_px + 40.0).clamp(400.0, 1200.0);
                    },
                    cx,
                ))
                .child(small_btn(
                    "st-reset-typo",
                    "서체·보기 초기화",
                    false,
                    ink,
                    accent,
                    |this, w, _| {
                        let d = reader_core::Settings::default();
                        this.settings.font = d.font;
                        this.settings.view.max_column_px = d.view.max_column_px;
                        this.settings.view.margin_px = d.view.margin_px;
                        this.settings.view.alignment = d.view.alignment;
                        this.ensure_font_resolved(w);
                    },
                    cx,
                ))
        }
        SettingsTab::Colors => {
            let ratio = wcag_contrast_ratio(&colors.background, &colors.text);
            let low = ratio < 4.5;
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(small_btn(
                            "th-paper",
                            "종이색",
                            app.settings.theme.preset == ThemePreset::Paper,
                            ink,
                            accent,
                            |this, _, _| this.settings.theme.preset = ThemePreset::Paper,
                            cx,
                        ))
                        .child(small_btn(
                            "th-light",
                            "밝게",
                            app.settings.theme.preset == ThemePreset::Light,
                            ink,
                            accent,
                            |this, _, _| this.settings.theme.preset = ThemePreset::Light,
                            cx,
                        ))
                        .child(small_btn(
                            "th-dark",
                            "어둡게",
                            app.settings.theme.preset == ThemePreset::Dark,
                            ink,
                            accent,
                            |this, _, _| this.settings.theme.preset = ThemePreset::Dark,
                            cx,
                        )),
                )
                .child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(if low {
                            hex_to_hsla("#D97706")
                        } else {
                            line
                        })
                        .text_xs()
                        .text_color(if low {
                            hex_to_hsla("#F59E0B")
                        } else {
                            ink
                        })
                        .child(format!(
                            "본문/배경 명암 대비: {ratio:.2}:1 {}",
                            if low { "(낮음 주의)" } else { "(양호)" }
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("개별 8종 색상(#RRGGBB)은 settings.json에서 직접 수정 후 '다시 읽기'로 즉시 반영됩니다. 색상만 바꾸면 페이지 경계는 변하지 않습니다."),
                )
                .child(small_btn(
                    "th-reset",
                    "색상 초기화 (종이색)",
                    false,
                    ink,
                    accent,
                    |this, _, _| {
                        this.settings.theme.preset = ThemePreset::Paper;
                        this.settings.theme.custom = ThemeColors::paper();
                    },
                    cx,
                ))
        }
        SettingsTab::Controls => {
            let left_z = app.settings.mouse.left_zone;
            let right_z = app.settings.mouse.right_zone;
            let next_zone = |z: MouseZoneAction| match z {
                MouseZoneAction::PrevScreen => MouseZoneAction::NextScreen,
                MouseZoneAction::NextScreen => MouseZoneAction::ToggleTools,
                MouseZoneAction::ToggleTools => MouseZoneAction::None,
                MouseZoneAction::None => MouseZoneAction::PrevScreen,
            };
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("왼쪽 영역 클릭"))
                        .child(small_btn(
                            "mz-left",
                            zone_label(left_z),
                            false,
                            ink,
                            accent,
                            move |this, _, _| this.settings.mouse.left_zone = next_zone(left_z),
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("오른쪽 영역 클릭"))
                        .child(small_btn(
                            "mz-right",
                            zone_label(right_z),
                            false,
                            ink,
                            accent,
                            move |this, _, _| this.settings.mouse.right_zone = next_zone(right_z),
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(small_btn(
                            "mz-swap",
                            "좌우 교환",
                            false,
                            ink,
                            accent,
                            |this, _, _| {
                                std::mem::swap(
                                    &mut this.settings.mouse.left_zone,
                                    &mut this.settings.mouse.right_zone,
                                );
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "mz-reset",
                            "기본값",
                            false,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.mouse.left_zone = MouseZoneAction::PrevScreen;
                                this.settings.mouse.right_zone = MouseZoneAction::NextScreen;
                            },
                            cx,
                        )),
                )
                .child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(line)
                        .text_xs()
                        .text_color(muted)
                        .child(app.settings_path.display().to_string()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(small_btn(
                            "cfg-reload",
                            "다시 읽기",
                            false,
                            ink,
                            accent,
                            |this, w, _| this.reload_settings_from_disk(w),
                            cx,
                        ))
                        .child(small_btn(
                            "cfg-reset-only",
                            "설정만 초기화",
                            false,
                            ink,
                            accent,
                            |this, w, _| this.reset_settings_only(w),
                            cx,
                        ))
                        .child(small_btn(
                            "hist-clear",
                            "독서 기록만 삭제",
                            false,
                            ink,
                            accent,
                            |this, _, _| this.clear_history_only(),
                            cx,
                        )),
                )
        }
    };

    div()
        .id("overlay-right-panel")
        .absolute()
        .top(px(app.top_chrome_height()))
        .bottom_0()
        .right_0()
        .w(px(360.0))
        .bg(bar_bg)
        .border_l_1()
        .border_color(line)
        .flex()
        .flex_col()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(line)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("독서 설정"),
                )
                .child(small_btn(
                    "rp-close",
                    "×",
                    false,
                    ink,
                    accent,
                    |this, w, _| this.close_settings(true, w),
                    cx,
                )),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(line)
                .flex()
                .gap_1()
                .child(small_btn(
                    "st-typo",
                    "서체·보기",
                    app.settings_tab == SettingsTab::Typo,
                    ink,
                    accent,
                    |this, _, _| this.settings_tab = SettingsTab::Typo,
                    cx,
                ))
                .child(small_btn(
                    "st-colors",
                    "색상",
                    app.settings_tab == SettingsTab::Colors,
                    ink,
                    accent,
                    |this, _, _| this.settings_tab = SettingsTab::Colors,
                    cx,
                ))
                .child(small_btn(
                    "st-controls",
                    "조작·문서",
                    app.settings_tab == SettingsTab::Controls,
                    ink,
                    accent,
                    |this, _, _| this.settings_tab = SettingsTab::Controls,
                    cx,
                )),
        )
        .child(
            div()
                .id("rp-body")
                .flex_1()
                .overflow_y_scroll()
                .p_4()
                .child(body),
        )
        .child(
            div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(line)
                .flex()
                .justify_end()
                .gap_2()
                .child(small_btn(
                    "rp-cancel",
                    "취소",
                    false,
                    ink,
                    accent,
                    |this, w, _| this.close_settings(true, w),
                    cx,
                ))
                .child(small_btn(
                    "rp-apply",
                    "적용",
                    true,
                    ink,
                    accent,
                    |this, w, _| this.close_settings(false, w),
                    cx,
                )),
        )
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    label: &'static str,
    val: String,
    ids: (&'static str, &'static str),
    ink: Hsla,
    muted: Hsla,
    accent: Hsla,
    on_dec: impl Fn(&mut KViewerApp, &mut gpui::Window, &mut Context<KViewerApp>) + 'static,
    on_inc: impl Fn(&mut KViewerApp, &mut gpui::Window, &mut Context<KViewerApp>) + 'static,
    cx: &mut Context<KViewerApp>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .text_xs()
        .child(div().text_color(muted).child(label))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(small_btn(ids.0, "−", false, ink, accent, on_dec, cx))
                .child(div().w(px(52.0)).text_color(ink).child(val))
                .child(small_btn(ids.1, "+", false, ink, accent, on_inc, cx)),
        )
}
