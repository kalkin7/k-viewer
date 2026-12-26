//! Overlay Left Panel (`폴더`/`최근`/`목차`) and Overlay Right Settings Panel (`서체·보기`/`색상`/`조작·문서`).
//! Both panels float over the reading stage without reflowing body text (D8 / T23).

use crate::assets::{IconName, render_icon};
use crate::{
    KViewerApp, LeftPanelTab, SettingsTab, hex_to_hsla, is_recommended_korean_font, theme_accent,
    theme_bar_bg,
};
use gpui::{
    Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use reader_core::{
    BookmarkSort, MouseZoneAction, StartupBehavior, TextAlignment, ThemeColors, ThemePreset,
    ViewMode, WrapPolicy, wcag_contrast_ratio,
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
        .whitespace_nowrap()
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

/// Format Unix timestamp (seconds) as KST `YYYY-MM-DD` without extra chrono dependency.
fn format_unix_date(secs: i64) -> String {
    let kst_days = (secs + 9 * 3600).div_euclid(86_400);
    let z = kst_days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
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
                            .child("표시할 TXT·EPUB·ZIP·7Z 파일이나 하위 폴더가 없습니다."),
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
        LeftPanelTab::Toc => {
            let mut col = div().flex().flex_col().gap_1();
            if let Some(tab) = app.active_tab_ref() {
                if !tab.nav_history.is_empty() {
                    col = col.child(small_btn(
                        "toc-back",
                        format!("← 이전 위치로 돌아가기 ({})", tab.nav_history.len()),
                        true,
                        ink,
                        accent,
                        |this, _, _| {
                            this.go_back();
                        },
                        cx,
                    ));
                }
                if let crate::BookContent::Epub {
                    book,
                    current_spine,
                } = &tab.content
                {
                    let cur_path = book
                        .sections
                        .get(*current_spine)
                        .map(|s| s.internal_path.as_str())
                        .unwrap_or("");
                    if book.toc.is_empty() {
                        col = col.child(
                            div()
                                .p_2()
                                .text_xs()
                                .text_color(muted)
                                .child("표시할 목차가 없습니다."),
                        );
                    } else {
                        for (idx, item) in book.toc.iter().enumerate() {
                            let is_cur = item.target_path == cur_path;
                            let target_path = item.target_path.clone();
                            let frag = item.fragment.clone();
                            let indent = (item.level.min(4) as f32) * 14.0;
                            col = col.child(
                                div()
                                    .id(("toc-item", idx))
                                    .pl(px(8.0 + indent))
                                    .pr_2()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(if is_cur {
                                        Hsla { a: 0.14, ..accent }
                                    } else {
                                        Hsla { a: 0.0, ..ink }
                                    })
                                    .text_xs()
                                    .text_color(if is_cur { accent } else { ink })
                                    .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.jump_to_epub_target(
                                            &target_path,
                                            frag.as_deref(),
                                            false,
                                        );
                                        this.left_panel_open = false;
                                        cx.notify();
                                    }))
                                    .child(item.title.clone()),
                            );
                        }
                    }
                } else if let crate::BookContent::Txt {
                    chapters,
                    zip_source,
                    ..
                } = &tab.content
                {
                    let detect_on = app.settings.text.detect_chapters;
                    let mut controls = div().flex().flex_wrap().gap_1().child(small_btn(
                        "txt-toc-toggle",
                        if detect_on {
                            "회차 인식: 켜짐"
                        } else {
                            "회차 인식: 꺼짐"
                        },
                        detect_on,
                        ink,
                        accent,
                        |this, _, _| this.toggle_detect_chapters(),
                        cx,
                    ));
                    if detect_on {
                        controls = controls.child(small_btn(
                            "txt-toc-rescan",
                            "다시 탐색",
                            false,
                            ink,
                            accent,
                            |this, _, _| this.rescan_active_txt_chapters(),
                            cx,
                        ));
                    }
                    if zip_source.is_some() {
                        controls = controls.child(small_btn(
                            "txt-zip-list",
                            "ZIP 목록",
                            false,
                            accent,
                            accent,
                            |this, _, _| this.open_zip_picker_for_active_tab(),
                            cx,
                        ));
                    }
                    col = col.child(controls);

                    if !detect_on {
                        col = col
                            .child(
                                div()
                                    .id("txt-toc-home-off")
                                    .px_2()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(ink)
                                    .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.jump_to_txt_chapter(0);
                                        this.left_panel_open = false;
                                        cx.notify();
                                    }))
                                    .child("처음으로"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("회차 자동 인식이 꺼져 있습니다."),
                            );
                    } else {
                        let toc_items = reader_core::txt_toc_entries(chapters);
                        let cur_orig =
                            tab.display_to_orig(tab.history.current_start(), app.txt_raw_preview);
                        let cur_idx = reader_core::current_txt_chapter_index(chapters, cur_orig);
                        let show_count = toc_items.len().min(app.toc_display_limit);
                        for (idx, item) in toc_items.iter().take(show_count).enumerate() {
                            let is_cur = !item.is_fallback && cur_idx == Some(idx);
                            let target_off = item.utf8_byte_offset;
                            col = col.child(
                                div()
                                    .id(("txt-toc-item", idx))
                                    .px_2()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(if is_cur {
                                        Hsla { a: 0.14, ..accent }
                                    } else {
                                        Hsla { a: 0.0, ..ink }
                                    })
                                    .text_xs()
                                    .text_color(if is_cur { accent } else { ink })
                                    .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.jump_to_txt_chapter(target_off);
                                        this.left_panel_open = false;
                                        cx.notify();
                                    }))
                                    .child(item.title.clone()),
                            );
                        }
                        if toc_items.len() > app.toc_display_limit {
                            let rem = toc_items.len() - app.toc_display_limit;
                            col = col.child(small_btn(
                                "txt-toc-more",
                                format!("더 보기 (+{}건)", rem.min(200)),
                                false,
                                accent,
                                accent,
                                |this, _, _| this.toc_display_limit += 200,
                                cx,
                            ));
                        }
                    }
                }
            } else {
                col = col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("열린 문서가 없습니다."),
                );
            }
            col
        }
        LeftPanelTab::Bookmarks => {
            let mut col = div().flex().flex_col().gap_2();
            col = col.child(small_btn(
                "bm-add-here",
                "현재 위치 책갈피 추가 (Ctrl+B)",
                true,
                ink,
                accent,
                |this, _, _| this.toggle_bookmark_here(),
                cx,
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(small_btn(
                        "bm-sort-date",
                        "최신순",
                        app.settings.text.bookmark_sort == BookmarkSort::DateDesc,
                        ink,
                        accent,
                        |this, _, _| this.set_bookmark_sort(BookmarkSort::DateDesc),
                        cx,
                    ))
                    .child(small_btn(
                        "bm-sort-pos",
                        "문서 위치순",
                        app.settings.text.bookmark_sort == BookmarkSort::PositionAsc,
                        ink,
                        accent,
                        |this, _, _| this.set_bookmark_sort(BookmarkSort::PositionAsc),
                        cx,
                    )),
            );
            if app.last_deleted_bookmark.is_some() {
                col = col.child(small_btn(
                    "bm-undo",
                    "방금 삭제한 책갈피 되돌리기",
                    false,
                    accent,
                    accent,
                    |this, _, _| this.undo_delete_bookmark(),
                    cx,
                ));
            }
            if app.bookmarks.is_empty() {
                col = col.child(
                    div()
                        .p_2()
                        .text_xs()
                        .text_color(muted)
                        .child("저장된 책갈피가 없습니다."),
                );
            } else {
                for (i, bm) in app.bookmarks.iter().enumerate() {
                    let anchor = bm.anchor.clone();
                    let bm_id = bm.id;
                    let sec_label = if bm.anchor.section_id.0.starts_with("epub:") {
                        bm.anchor
                            .section_id
                            .0
                            .split(':')
                            .nth(2)
                            .unwrap_or("장")
                            .to_string()
                    } else {
                        "본문".to_string()
                    };
                    let excerpt = if bm.excerpt.is_empty() {
                        "(빈 위치)".to_string()
                    } else {
                        bm.excerpt.clone()
                    };
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .p_2()
                            .rounded_md()
                            .bg(bg)
                            .border_1()
                            .border_color(line)
                            .child(
                                div()
                                    .id(("bm-open", i))
                                    .flex_1()
                                    .cursor_pointer()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.jump_to_anchor(&anchor, true);
                                        this.left_panel_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(heading)
                                            .child(format!(
                                                "{sec_label} · {}",
                                                format_unix_date(bm.created_at)
                                            )),
                                    )
                                    .child(div().text_xs().text_color(ink).child(excerpt)),
                            )
                            .child(small_btn(
                                ("bm-del", i),
                                "×",
                                false,
                                muted,
                                accent,
                                move |this, _, _| this.delete_bookmark_by_id(bm_id),
                                cx,
                            )),
                    );
                }
            }
            col
        }
        LeftPanelTab::Search => {
            let mut col = div().flex().flex_col().gap_2();

            if app.search_in_progress {
                col = col.child(
                    div()
                        .text_xs()
                        .text_color(accent)
                        .child("본문을 검색하는 중..."),
                );
            } else if !app.search_query.is_empty() {
                col = col.child(div().text_xs().text_color(muted).child(format!(
                    "'{}' — {}건 일치",
                    app.search_query,
                    app.search_results.len()
                )));
            }

            if !app.search_history_items.is_empty() || !app.settings.text.search_history {
                let hist_head = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child("최근 검색어"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(small_btn(
                                "sr-hist-toggle",
                                if app.settings.text.search_history {
                                    "기록 ON"
                                } else {
                                    "기록 OFF"
                                },
                                app.settings.text.search_history,
                                ink,
                                accent,
                                |this, _, _| this.toggle_search_history(),
                                cx,
                            ))
                            .child(small_btn(
                                "sr-hist-clear",
                                "지우기",
                                false,
                                muted,
                                accent,
                                |this, _, _| this.clear_search_history(),
                                cx,
                            )),
                    );
                if !app.search_history_items.is_empty() {
                    let mut chips = div().flex().flex_wrap().gap_1();
                    for (hi, hq) in app.search_history_items.iter().take(12).enumerate() {
                        let q_run = hq.clone();
                        let q_del = hq.clone();
                        chips = chips.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .pl_2()
                                .pr_1()
                                .py_1()
                                .rounded_sm()
                                .bg(bg)
                                .border_1()
                                .border_color(line)
                                .child(
                                    div()
                                        .id(("sr-hq", hi))
                                        .text_xs()
                                        .text_color(ink)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(accent))
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.run_search_from_history(q_run.clone(), w, cx);
                                            cx.notify();
                                        }))
                                        .child(hq.clone()),
                                )
                                .child(
                                    div()
                                        .id(("sr-hq-del", hi))
                                        .text_xs()
                                        .text_color(muted)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(ink))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.remove_search_history_item(&q_del);
                                            cx.notify();
                                        }))
                                        .child("×"),
                                ),
                        );
                    }
                    col = col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(hist_head)
                            .child(chips),
                    );
                } else {
                    col = col.child(hist_head);
                }
            }

            let show_count = app.search_results.len().min(app.search_display_limit);
            for (i, hit) in app.search_results.iter().take(show_count).enumerate() {
                let is_active = app.search_active_idx == Some(i);
                col = col.child(
                    div()
                        .id(("sr-hit", i))
                        .p_2()
                        .rounded_md()
                        .bg(if is_active {
                            Hsla { a: 0.16, ..accent }
                        } else {
                            bg
                        })
                        .border_1()
                        .border_color(if is_active { accent } else { line })
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .hover(|s| s.bg(Hsla { a: 0.10, ..accent }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.jump_to_search_hit(i, true);
                            this.left_panel_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_active { accent } else { muted })
                                .child(hit.section_title.clone()),
                        )
                        .child(div().text_xs().text_color(ink).child(hit.excerpt.clone())),
                );
            }
            if app.search_results.len() > app.search_display_limit {
                let rem = app.search_results.len() - app.search_display_limit;
                col = col.child(small_btn(
                    "sr-more",
                    format!("더 보기 (+{}건)", rem.min(100)),
                    false,
                    accent,
                    accent,
                    |this, _, _| this.search_display_limit += 100,
                    cx,
                ));
            }
            col
        }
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
                .child(
                    div()
                        .id("lp-close")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.left_panel_open = false;
                            cx.notify();
                        }))
                        .child(render_icon(IconName::Close, 14.0, ink)),
                ),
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
                ))
                .child(small_btn(
                    "lt-bm",
                    "책갈피",
                    app.left_tab == LeftPanelTab::Bookmarks,
                    ink,
                    accent,
                    |this, _, _| {
                        this.refresh_bookmarks();
                        this.left_tab = LeftPanelTab::Bookmarks;
                    },
                    cx,
                ))
                .child(small_btn(
                    "lt-search",
                    "검색",
                    app.left_tab == LeftPanelTab::Search,
                    ink,
                    accent,
                    |this, w, cx| {
                        this.left_tab = LeftPanelTab::Search;
                        this.left_panel_open = true;
                        this.open_search_panel(w, cx);
                    },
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
            let total_fonts = app.installed_fonts.len();
            let filtered_fonts: Vec<String> = app
                .installed_fonts
                .iter()
                .filter(|name| !app.font_filter_korean_only || is_recommended_korean_font(name))
                .cloned()
                .collect();
            let display_fonts = if filtered_fonts.is_empty() {
                app.installed_fonts.clone()
            } else {
                filtered_fonts
            };

            let mut col = div()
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
                        .font_family(app.resolved_font.clone())
                        .font_weight(FontWeight(f.weight as f32))
                        .text_base()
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
                                    |this, _, _| {
                                        this.set_view_mode(ViewMode::Single);
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-m-spread",
                                    "두 쪽",
                                    v.mode == ViewMode::Spread,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.set_view_mode(ViewMode::Spread);
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-m-scroll",
                                    "스크롤",
                                    v.mode == ViewMode::Scroll,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.set_view_mode(ViewMode::Scroll);
                                        this.persist_settings_now();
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
                                    |this, _, _| {
                                        this.settings.view.alignment = TextAlignment::Left;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-al-just",
                                    "양쪽 정렬",
                                    v.alignment == TextAlignment::Justify,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.view.alignment = TextAlignment::Justify;
                                        this.persist_settings_now();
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
                        .gap_2()
                        .text_xs()
                        .child(div().text_color(muted).child("글꼴"))
                        .child(small_btn(
                            "st-font-toggle",
                            format!(
                                "{} {}",
                                f.family,
                                if app.font_picker_open { "▴" } else { "▾" }
                            ),
                            app.font_picker_open,
                            ink,
                            accent,
                            |this, _, _| this.font_picker_open = !this.font_picker_open,
                            cx,
                        )),
                );

            if app.font_picker_open {
                let mut list = div()
                    .id("font-list")
                    .h(px(196.0))
                    .overflow_y_scroll()
                    .p_1()
                    .rounded_md()
                    .bg(bg)
                    .border_1()
                    .border_color(line)
                    .flex()
                    .flex_col()
                    .gap_1();
                for (i, name) in display_fonts.into_iter().enumerate() {
                    let selected = app.settings.font.family.eq_ignore_ascii_case(&name);
                    let font_for_click = name.clone();
                    list = list.child(
                        div()
                            .id(("font-item", i))
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if selected {
                                Hsla { a: 0.18, ..accent }
                            } else {
                                Hsla { a: 0.0, ..ink }
                            })
                            .text_xs()
                            .text_color(if selected { accent } else { ink })
                            .hover(|s| s.bg(Hsla { a: 0.10, ..accent }))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.settings.font.family = font_for_click.clone();
                                this.ensure_font_resolved(w);
                                this.persist_settings_now();
                                cx.notify();
                            }))
                            .child(name),
                    );
                }

                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "ft-kr",
                                    "추천 한글",
                                    app.font_filter_korean_only,
                                    ink,
                                    accent,
                                    |this, _, _| this.font_filter_korean_only = true,
                                    cx,
                                ))
                                .child(small_btn(
                                    "ft-all",
                                    format!("전체 ({total_fonts}종)"),
                                    !app.font_filter_korean_only,
                                    ink,
                                    accent,
                                    |this, _, _| this.font_filter_korean_only = false,
                                    cx,
                                )),
                        )
                        .child(list),
                );
            }

            let cur_w = f.weight;
            col = col
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(div().text_color(muted).child("굵기"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(small_btn(
                                    "fw-300",
                                    "300",
                                    cur_w == 300,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.weight = 300;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "fw-400",
                                    "400",
                                    cur_w == 400,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.weight = 400;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "fw-500",
                                    "500",
                                    cur_w == 500,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.weight = 500;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "fw-600",
                                    "600",
                                    cur_w == 600,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.weight = 600;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "fw-700",
                                    "700",
                                    cur_w == 700,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.weight = 700;
                                        this.persist_settings_now();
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
                                    |this, _, _| {
                                        this.settings.font.wrap = WrapPolicy::Word;
                                        this.persist_settings_now();
                                    },
                                    cx,
                                ))
                                .child(small_btn(
                                    "st-w-graph",
                                    "글자",
                                    f.wrap == WrapPolicy::Grapheme,
                                    ink,
                                    accent,
                                    |this, _, _| {
                                        this.settings.font.wrap = WrapPolicy::Grapheme;
                                        this.persist_settings_now();
                                    },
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
                    |this, _, _| {
                        this.adjust_font_size(-1.0);
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.adjust_font_size(1.0);
                        this.persist_settings_now();
                    },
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
                            (((this.settings.font.line_height - 0.1) * 10.0).round() / 10.0)
                                .clamp(1.1, 2.5);
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.settings.font.line_height =
                            (((this.settings.font.line_height + 0.1) * 10.0).round() / 10.0)
                                .clamp(1.1, 2.5);
                        this.persist_settings_now();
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
                            (((this.settings.font.letter_px - 0.2) * 10.0).round() / 10.0)
                                .clamp(-1.0, 5.0);
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.settings.font.letter_px =
                            (((this.settings.font.letter_px + 0.2) * 10.0).round() / 10.0)
                                .clamp(-1.0, 5.0);
                        this.persist_settings_now();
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
                            (((this.settings.font.paragraph_em - 0.1) * 10.0).round() / 10.0)
                                .clamp(0.0, 2.0);
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.settings.font.paragraph_em =
                            (((this.settings.font.paragraph_em + 0.1) * 10.0).round() / 10.0)
                                .clamp(0.0, 2.0);
                        this.persist_settings_now();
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
                            (((this.settings.font.indent_em - 0.5) * 10.0).round() / 10.0)
                                .clamp(0.0, 3.0);
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.settings.font.indent_em =
                            (((this.settings.font.indent_em + 0.5) * 10.0).round() / 10.0)
                                .clamp(0.0, 3.0);
                        this.persist_settings_now();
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
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        let m = (this.settings.view.margin_px[1] + 8.0).clamp(0.0, 120.0);
                        this.settings.view.margin_px[1] = m;
                        this.settings.view.margin_px[3] = m;
                        this.persist_settings_now();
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
                        this.persist_settings_now();
                    },
                    |this, _, _| {
                        this.settings.view.max_column_px =
                            (this.settings.view.max_column_px + 40.0).clamp(400.0, 1200.0);
                        this.persist_settings_now();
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
                        this.persist_settings_now();
                    },
                    cx,
                ));
            col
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
                            |this, _, _| {
                                this.settings.theme.preset = ThemePreset::Paper;
                                this.persist_settings_now();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "th-light",
                            "밝게",
                            app.settings.theme.preset == ThemePreset::Light,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.theme.preset = ThemePreset::Light;
                                this.persist_settings_now();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "th-dark",
                            "어둡게",
                            app.settings.theme.preset == ThemePreset::Dark,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.theme.preset = ThemePreset::Dark;
                                this.persist_settings_now();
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
                        this.persist_settings_now();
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

            let mut slots_col = div().flex().flex_col().gap_2();
            for slot_id in ["1", "2", "3"] {
                let summary = app
                    .settings
                    .slots
                    .get(slot_id)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "비어 있음".to_string());
                let has_slot = app.settings.slots.contains_key(slot_id);
                let sid_save = slot_id;
                let sid_load = slot_id;
                let sid_del = slot_id;
                let mut actions = div().flex().gap_1();
                if has_slot {
                    actions = actions.child(small_btn(
                        format!("slot-load-{slot_id}"),
                        "불러오기",
                        true,
                        ink,
                        accent,
                        move |this, w, _| this.load_slot(sid_load, w),
                        cx,
                    ));
                }
                actions = actions.child(small_btn(
                    format!("slot-save-{slot_id}"),
                    "저장",
                    false,
                    ink,
                    accent,
                    move |this, _, _| this.save_slot(sid_save),
                    cx,
                ));
                if has_slot {
                    actions = actions.child(small_btn(
                        format!("slot-del-{slot_id}"),
                        "×",
                        false,
                        muted,
                        accent,
                        move |this, _, _| this.clear_slot(sid_del),
                        cx,
                    ));
                }
                slots_col = slots_col.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(line)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(heading)
                                        .child(format!("슬롯 {slot_id}")),
                                )
                                .child(actions),
                        )
                        .child(div().text_xs().text_color(muted).child(summary)),
                );
            }

            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("설정 저장 슬롯"),
                )
                .child(slots_col)
                .child(
                    div()
                        .mt_2()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("시작 동작"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(small_btn(
                            "startup-start-screen",
                            "시작 화면 표시",
                            app.settings.startup == StartupBehavior::StartScreen,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.startup = StartupBehavior::StartScreen;
                                this.persist_settings_now();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "startup-restore-last",
                            "마지막 파일 다시 열기",
                            app.settings.startup == StartupBehavior::RestoreLast,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.startup = StartupBehavior::RestoreLast;
                                this.persist_settings_now();
                            },
                            cx,
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("파일 없이 실행할 때 시작 화면을 열거나 마지막에 열려 있던 탭을 그대로 복원합니다."),
                )
                .child(
                    div()
                        .mt_2()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("마우스 클릭 영역"),
                )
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
                            move |this, _, _| {
                                this.settings.mouse.left_zone = next_zone(left_z);
                                this.persist_settings_now();
                            },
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
                            move |this, _, _| {
                                this.settings.mouse.right_zone = next_zone(right_z);
                                this.persist_settings_now();
                            },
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
                                this.persist_settings_now();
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
                                this.persist_settings_now();
                            },
                            cx,
                        )),
                )
                .child(
                    div()
                        .mt_2()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("TXT 문단 정리 (원본 파일 비변경)"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(small_btn(
                            "txt-collapse-blank",
                            "연속 빈 줄 정리",
                            app.settings.text.collapse_blank_lines,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.text.collapse_blank_lines =
                                    !this.settings.text.collapse_blank_lines;
                                this.apply_txt_cleanup_settings();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "txt-join-wrap",
                            "강제 개행 연결",
                            app.settings.text.join_wrapped_lines,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.text.join_wrapped_lines =
                                    !this.settings.text.join_wrapped_lines;
                                this.apply_txt_cleanup_settings();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "txt-raw-preview",
                            "원문 보기",
                            app.txt_raw_preview,
                            ink,
                            accent,
                            |this, _, _| this.toggle_txt_raw_preview(),
                            cx,
                        ))
                        .child(small_btn(
                            "txt-detect-chapters",
                            "회차 자동 인식",
                            app.settings.text.detect_chapters,
                            ink,
                            accent,
                            |this, _, _| this.toggle_detect_chapters(),
                            cx,
                        ))
                        .child(small_btn(
                            "txt-next-file-end",
                            "끝 화면에서 다음 파일 열기",
                            app.settings.text.next_file_at_end,
                            ink,
                            accent,
                            |this, _, _| {
                                this.settings.text.next_file_at_end =
                                    !this.settings.text.next_file_at_end;
                                this.persist_settings_now();
                            },
                            cx,
                        ))
                        .child(small_btn(
                            "sr-hist-opt",
                            "검색어 기록 저장",
                            app.settings.text.search_history,
                            ink,
                            accent,
                            |this, _, _| this.toggle_search_history(),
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
        SettingsTab::Shortcuts => {
            let mut col = div().flex().flex_col().gap_2().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("변경 또는 + 클릭 후 원하는 키 조합을 누르세요 (Esc 취소)."),
                    )
                    .child(small_btn(
                        "sc-reset-all",
                        "기본값",
                        false,
                        ink,
                        accent,
                        |this, _, _| this.reset_shortcuts_only(),
                        cx,
                    )),
            );

            if let Some(msg) = &app.shortcut_conflict_msg {
                col = col.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(bg)
                        .border_1()
                        .border_color(hex_to_hsla("#D97706"))
                        .text_xs()
                        .text_color(hex_to_hsla("#D97706"))
                        .child(msg.clone()),
                );
            }

            const CATEGORIES: &[&str] = &["파일·탭", "이동", "보기·서체", "도구"];
            for cat in CATEGORIES {
                col = col.child(
                    div()
                        .mt_2()
                        .pb_1()
                        .border_b_1()
                        .border_color(line)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child(*cat),
                );
                for cmd in reader_core::ALL_COMMANDS
                    .iter()
                    .filter(|c| c.category == *cat)
                {
                    let is_capturing = app
                        .capturing_shortcut
                        .as_ref()
                        .is_some_and(|cap| cap.command_id == cmd.id);
                    let keys = reader_core::effective_keys_for(&app.settings, cmd.id);
                    let cmd_id_replace = cmd.id.to_string();
                    let cmd_id_add = cmd.id.to_string();

                    let mut pills = div().flex().flex_wrap().items_center().gap_1();
                    if is_capturing {
                        pills = pills.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(Hsla { a: 0.16, ..accent })
                                .text_xs()
                                .text_color(accent)
                                .child("키 조합을 누르세요... (Esc 취소)"),
                        );
                    } else if keys.is_empty() {
                        pills = pills.child(div().text_xs().text_color(muted).child("(해제됨)"));
                    } else {
                        for (kidx, kspec) in keys.iter().enumerate() {
                            let cmd_id_del = cmd.id.to_string();
                            pills = pills.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .pl_2()
                                    .pr_1()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(bar_bg)
                                    .border_1()
                                    .border_color(line)
                                    .text_xs()
                                    .text_color(ink)
                                    .child(kspec.clone())
                                    .child(
                                        div()
                                            .id(gpui::SharedString::from(format!(
                                                "sc-del-{}-{kidx}",
                                                cmd.id
                                            )))
                                            .px_1()
                                            .rounded_sm()
                                            .cursor_pointer()
                                            .text_color(muted)
                                            .hover(|s| s.bg(Hsla { a: 0.14, ..accent }))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.remove_shortcut_binding(&cmd_id_del, kidx);
                                                cx.notify();
                                            }))
                                            .child("×"),
                                    ),
                            );
                        }
                    }

                    let mut actions = div().flex().items_center().gap_1();
                    if is_capturing {
                        actions = actions.child(small_btn(
                            gpui::SharedString::from(format!("sc-cancel-{}", cmd.id)),
                            "취소",
                            true,
                            ink,
                            accent,
                            |this, _, _| this.cancel_shortcut_capture(),
                            cx,
                        ));
                    } else {
                        actions = actions
                            .child(small_btn(
                                gpui::SharedString::from(format!("sc-set-{}", cmd.id)),
                                "변경",
                                false,
                                ink,
                                accent,
                                move |this, w, cx| {
                                    this.start_shortcut_capture(
                                        cmd_id_replace.clone(),
                                        false,
                                        w,
                                        cx,
                                    )
                                },
                                cx,
                            ))
                            .child(small_btn(
                                gpui::SharedString::from(format!("sc-add-{}", cmd.id)),
                                "+",
                                false,
                                ink,
                                accent,
                                move |this, w, cx| {
                                    this.start_shortcut_capture(cmd_id_add.clone(), true, w, cx)
                                },
                                cx,
                            ));
                    }

                    col = col.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(bg)
                            .border_1()
                            .border_color(if is_capturing { accent } else { line })
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(div().text_xs().text_color(heading).child(cmd.label))
                                    .child(actions),
                            )
                            .child(pills),
                    );
                }
            }
            col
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
                        .child("환경 설정"),
                )
                .child(
                    div()
                        .id("rp-close")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.close_settings(w);
                            cx.notify();
                        }))
                        .child(render_icon(IconName::Close, 14.0, ink)),
                ),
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
                    |this, _, _| {
                        this.capturing_shortcut = None;
                        this.settings_tab = SettingsTab::Typo;
                    },
                    cx,
                ))
                .child(small_btn(
                    "st-colors",
                    "색상",
                    app.settings_tab == SettingsTab::Colors,
                    ink,
                    accent,
                    |this, _, _| {
                        this.capturing_shortcut = None;
                        this.settings_tab = SettingsTab::Colors;
                    },
                    cx,
                ))
                .child(small_btn(
                    "st-controls",
                    "조작·문서",
                    app.settings_tab == SettingsTab::Controls,
                    ink,
                    accent,
                    |this, _, _| {
                        this.capturing_shortcut = None;
                        this.settings_tab = SettingsTab::Controls;
                    },
                    cx,
                ))
                .child(small_btn(
                    "st-shortcuts",
                    "단축키",
                    app.settings_tab == SettingsTab::Shortcuts,
                    ink,
                    accent,
                    |this, _, _| {
                        this.capturing_shortcut = None;
                        this.settings_tab = SettingsTab::Shortcuts;
                    },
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
                    "rp-revert",
                    "되돌리기",
                    false,
                    ink,
                    accent,
                    |this, w, _| this.revert_settings_snapshot(w),
                    cx,
                ))
                .child(small_btn(
                    "rp-done",
                    "닫기",
                    true,
                    ink,
                    accent,
                    |this, w, _| this.close_settings(w),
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

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Overlay picker for choosing a TXT entry inside a multi-file ZIP archive (R06 / T13).
pub fn render_zip_picker_overlay(
    app: &KViewerApp,
    cx: &mut Context<KViewerApp>,
) -> impl IntoElement {
    let colors = app.settings.theme.active_colors();
    let bar_bg = theme_bar_bg(app.settings.theme.preset, &colors);
    let bg = hex_to_hsla(&colors.background);
    let ink = hex_to_hsla(&colors.text);
    let heading = hex_to_hsla(&colors.heading);
    let muted = hex_to_hsla(&colors.muted);
    let accent = theme_accent(app.settings.theme.preset);
    let line = Hsla { a: 0.16, ..ink };
    let backdrop: Hsla = gpui::Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.42,
    }
    .into();

    let Some(picker) = app.zip_picker.as_ref() else {
        return div().id("zip-picker-empty").into_any_element();
    };
    let zip_name = picker.catalog.zip_name.clone();
    let zip_path = picker.catalog.zip_path.clone();
    let entry_count = picker.catalog.entries.len();
    let has_nested = picker.catalog.has_nested_zip;
    let has_cp949 = picker.catalog.has_cp949_candidates();
    let use_cp949 = picker.use_cp949_names;

    let archive_kind = picker.catalog.kind;
    let mut list = div()
        .id("zip-picker-list")
        .max_h(px(420.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1();

    for (i, entry) in picker.catalog.entries.iter().enumerate() {
        let entry_clone = entry.clone();
        let zip_name_clone = zip_name.clone();
        let zip_path_clone = zip_path.clone();
        let label = if use_cp949 {
            entry
                .cp949_candidate
                .as_deref()
                .unwrap_or(&entry.internal_path)
                .to_string()
        } else {
            entry.internal_path.clone()
        };
        list = list.child(
            div()
                .id(("zip-entry", i))
                .px_3()
                .py_2()
                .rounded_md()
                .bg(bg)
                .border_1()
                .border_color(line)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .cursor_pointer()
                .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(zp) = &zip_path_clone {
                        this.open_zip_txt_entry(
                            archive_kind,
                            zp,
                            &zip_name_clone,
                            &entry_clone,
                            None,
                        );
                    }
                    cx.notify();
                }))
                .child(div().text_xs().text_color(ink).child(label))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format_file_size(entry.uncompressed_size)),
                ),
        );
    }

    let mut card = div()
        .id("zip-picker-card")
        .w(px(520.0))
        .max_w(px(640.0))
        .p_5()
        .rounded_xl()
        .bg(bar_bg)
        .border_1()
        .border_color(line)
        .flex()
        .flex_col()
        .gap_3()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(heading)
                                .child(zip_name),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("TXT 파일 {entry_count}개 · 자연 정렬")),
                        ),
                )
                .child(
                    div()
                        .id("zip-picker-close")
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.zip_picker = None;
                            cx.notify();
                        }))
                        .child(render_icon(IconName::Close, 14.0, ink)),
                ),
        );

    if has_cp949 {
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(small_btn(
                    "zip-name-utf8",
                    "파일명: UTF-8 우선",
                    !use_cp949,
                    ink,
                    accent,
                    |this, _, _| {
                        if let Some(p) = &mut this.zip_picker {
                            p.use_cp949_names = false;
                        }
                    },
                    cx,
                ))
                .child(small_btn(
                    "zip-name-cp949",
                    "한국어(CP949) 후보",
                    use_cp949,
                    ink,
                    accent,
                    |this, _, _| {
                        if let Some(p) = &mut this.zip_picker {
                            p.use_cp949_names = true;
                        }
                    },
                    cx,
                )),
        );
    }

    if has_nested {
        card = card.child(
            div()
                .p_2()
                .rounded_md()
                .bg(bg)
                .border_1()
                .border_color(line)
                .text_xs()
                .text_color(muted)
                .child(
                    "중첩된 압축 파일(.zip/.7z/.rar)은 보안 및 명세에 따라 목록에서 제외했습니다.",
                ),
        );
    }

    card = card.child(list);

    div()
        .id("zip-picker-backdrop")
        .absolute()
        .inset_0()
        .bg(backdrop)
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.zip_picker = None;
                cx.notify();
            }),
        )
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(card)
        .into_any_element()
}

pub fn render_goto_overlay(app: &KViewerApp, cx: &mut Context<KViewerApp>) -> impl IntoElement {
    let colors = app.settings.theme.active_colors();
    let bar_bg = theme_bar_bg(app.settings.theme.preset, &colors);
    let bg = hex_to_hsla(&colors.background);
    let ink = hex_to_hsla(&colors.text);
    let heading = hex_to_hsla(&colors.heading);
    let muted = hex_to_hsla(&colors.muted);
    let accent = theme_accent(app.settings.theme.preset);
    let line = Hsla { a: 0.16, ..ink };
    let backdrop: Hsla = gpui::Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.36,
    }
    .into();

    app.goto_input.update(cx, |input, _| {
        input.set_colors(bg, ink, muted, accent, line);
    });

    let mut card = div()
        .id("goto-card")
        .w(px(380.0))
        .p_4()
        .rounded_xl()
        .bg(bar_bg)
        .border_1()
        .border_color(line)
        .flex()
        .flex_col()
        .gap_3()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(heading)
                        .child("위치 / 줄 이동 (Ctrl+G)"),
                )
                .child(
                    div()
                        .id("goto-close")
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Hsla { a: 0.12, ..accent }))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.close_goto(w, cx);
                            cx.notify();
                        }))
                        .child(render_icon(IconName::Close, 14.0, ink)),
                ),
        )
        .child(app.goto_input.clone());

    if let Some(err) = &app.goto_error {
        card = card.child(
            div()
                .p_2()
                .rounded_md()
                .bg(bg)
                .border_1()
                .border_color(hex_to_hsla("#D97706"))
                .text_xs()
                .text_color(hex_to_hsla("#D97706"))
                .child(err.clone()),
        );
    }

    let card = card
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child("예: 1200 또는 1200줄 (줄 번호), 45% (문서 위치)"),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(small_btn(
                    "goto-cancel",
                    "취소",
                    false,
                    muted,
                    accent,
                    |this, w, cx| this.close_goto(w, cx),
                    cx,
                ))
                .child(small_btn(
                    "goto-submit",
                    "이동",
                    true,
                    ink,
                    accent,
                    |this, w, cx| {
                        let q = this.goto_input.read(cx).text().to_string();
                        this.submit_goto(q, w, cx);
                    },
                    cx,
                )),
        );

    div()
        .id("goto-backdrop")
        .absolute()
        .inset_0()
        .bg(backdrop)
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, _, w, cx| {
                this.close_goto(w, cx);
                cx.notify();
            }),
        )
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(card)
        .into_any_element()
}

pub fn render_floating_search_bar(
    app: &KViewerApp,
    cx: &mut Context<KViewerApp>,
) -> impl IntoElement {
    let colors = app.settings.theme.active_colors();
    let bar_bg = theme_bar_bg(app.settings.theme.preset, &colors);
    let bg = hex_to_hsla(&colors.background);
    let ink = hex_to_hsla(&colors.text);
    let muted = hex_to_hsla(&colors.muted);
    let accent = theme_accent(app.settings.theme.preset);
    let line = Hsla { a: 0.16, ..ink };

    app.search_input.update(cx, |input, _| {
        input.set_colors(bg, ink, muted, accent, line);
    });

    let count_label = if app.search_in_progress {
        "검색 중...".to_string()
    } else if !app.search_query.is_empty() {
        if app.search_results.is_empty() {
            "0/0".to_string()
        } else {
            format!(
                "{}/{}",
                app.search_active_idx.map(|i| i + 1).unwrap_or(1),
                app.search_results.len()
            )
        }
    } else {
        String::new()
    };

    let list_open = app.left_panel_open && app.left_tab == LeftPanelTab::Search;
    let mut main_row = div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().flex_1().min_w_0().child(app.search_input.clone()));

    if !count_label.is_empty() {
        main_row = main_row.child(
            div()
                .px_1()
                .text_xs()
                .text_color(muted)
                .whitespace_nowrap()
                .child(count_label),
        );
    }

    main_row = main_row
        .child(small_btn(
            "fsr-prev",
            "▲",
            false,
            ink,
            accent,
            |this, _, _| this.cycle_search_hit(false),
            cx,
        ))
        .child(small_btn(
            "fsr-next",
            "▼",
            false,
            ink,
            accent,
            |this, _, _| this.cycle_search_hit(true),
            cx,
        ))
        .child(small_btn(
            "fsr-list",
            "목록",
            list_open,
            ink,
            accent,
            |this, _, _| this.toggle_search_results_list(),
            cx,
        ))
        .child(small_btn(
            "fsr-close",
            "×",
            false,
            muted,
            accent,
            |this, w, cx| this.cancel_search(w, cx),
            cx,
        ));

    let mut box_el = div()
        .id("floating-search-bar")
        .absolute()
        .top(px(app.top_chrome_height() + 8.0))
        .right(px(16.0))
        .w(px(450.0))
        .max_w(px(520.0))
        .p_2()
        .rounded_lg()
        .bg(bar_bg)
        .border_1()
        .border_color(line)
        .flex()
        .flex_col()
        .gap_1()
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(main_row);

    if app.search_results.is_empty()
        && !app.search_in_progress
        && app.settings.text.search_history
        && !app.search_history_items.is_empty()
        && !list_open
    {
        let mut chips = div().flex().flex_wrap().items_center().gap_1().pt_1();
        for (i, hq) in app.search_history_items.iter().take(5).enumerate() {
            let q_run = hq.clone();
            chips = chips.child(
                div()
                    .id(("fsr-hq", i))
                    .px_2()
                    .py(px(2.0))
                    .rounded_sm()
                    .bg(bg)
                    .border_1()
                    .border_color(line)
                    .text_xs()
                    .text_color(ink)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|s| s.border_color(accent).text_color(accent))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.run_search_from_history(q_run.clone(), w, cx);
                        cx.notify();
                    }))
                    .child(hq.clone()),
            );
        }
        box_el = box_el.child(chips);
    }

    box_el.into_any_element()
}
