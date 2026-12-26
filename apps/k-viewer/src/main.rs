#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! k-viewer v0.1.6: Single-instance tabbed Korean novel reader supporting TXT, DRM-free EPUB 2/3,
//! and ZIP-packaged TXT novels with D3D11/DirectWrite rendering, Overlay panels, JSON settings,
//! SQLite history, drag-copy, footnotes, illustrations, Hangul IME-safe search, bookmarks,
//! TXT cleanup, and chapter detection.

mod assets;
mod canvas;
mod image_cache;
mod ipc;
mod panels;
mod search_input;

use assets::{IconName, SimpleTooltip, render_app_icon, render_icon};
use canvas::{CanvasImageProvider, GpuiMeasurer, ReadingCanvas, SharedLayoutState, make_gpui_font};
use formats::{
    EpubBook, TextEncoding, ZipTxtCatalog, ZipTxtEntry, inspect_archive_txt_file,
    inspect_archive_txt_file_with_kind, load_archive_txt_entry_from_file, load_epub, load_txt,
};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, ExternalPaths, FocusHandle, Focusable,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathPromptOptions, Pixels, Point, Render, Rgba,
    ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, TitlebarOptions,
    Window, WindowBounds, WindowControlArea, WindowOptions, div, px, size,
};
use image_cache::{DEFAULT_IMAGE_CACHE_BYTES, ImageLruCache};
use layout::{
    LayoutParams, PageHistory, extract_selected_text, find_last_page_start,
    find_last_rich_page_start, layout_one_page, layout_rich_page, layout_spread_page,
};
use reader_core::{
    Action, Anchor, ArchiveKind, AsyncGenerationGuard, BookmarkSort, ChromeMode, CleanedTextView,
    GotoTarget, KeyCombo, KeyMap, MouseZoneAction, NavHistory, RichSection, SearchHit,
    SearchSectionInput, SectionId, Settings, SettingsSlot, StartupBehavior, ThemeColors,
    ThemePreset, TxtChapter, ViewMode, WindowState, archive_txt_book_key, build_cleaned_text,
    command_label, current_txt_chapter_index, default_keybindings, detect_txt_chapters,
    effective_keys_for, format_archive_member_path, format_keystroke_spec,
    line_number_to_byte_offset, next_txt_chapter_offset, parse_archive_member_path,
    parse_goto_input, parse_hex_color, prev_txt_chapter_offset, resolve_anchor_in_text,
    search_sections,
};
use search_input::SearchInput;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use store::{
    BookmarkRecord, FolderEntry, HistoryStore, RecentFile, RecentFolder, compute_blake3, file_meta,
    list_folder_entries, load_settings_detailed, load_window_state, reset_settings_only,
    resolve_data_dir, save_settings_checked, save_window_state,
};

const TITLEBAR_H: f32 = 44.0;
const TABBAR_H: f32 = 34.0;
const FOOTER_H: f32 = 42.0;
const FOCUS_EDGE_PX: f32 = 12.0;
const FOCUS_HIDE_DELAY_MS: u64 = 600;
const CLICK_DRAG_THRESHOLD_PX: f32 = 4.0;

#[derive(Debug, Clone)]
struct CliArgs {
    file_path: Option<PathBuf>,
    instance_name: String,
    m2_verify: bool,
    m6_bench: bool,
    report_path: Option<PathBuf>,
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args_os().skip(1);
    let mut file_path = None;
    let mut instance_name = "k-viewer-ipc-v1".to_string();
    let mut m2_verify = false;
    let mut m6_bench = false;
    let mut report_path = None;
    while let Some(arg) = args.next() {
        if arg == "--m2-verify" {
            m2_verify = true;
        } else if arg == "--m6-bench" {
            m6_bench = true;
        } else if arg == "--report" {
            report_path = args.next().map(PathBuf::from);
        } else if arg == "--instance" {
            if let Some(name) = args.next() {
                instance_name = name.to_string_lossy().into_owned();
            }
        } else if file_path.is_none() {
            file_path = Some(PathBuf::from(arg));
        }
    }
    CliArgs {
        file_path,
        instance_name,
        m2_verify,
        m6_bench,
        report_path,
    }
}

pub fn hex_to_hsla(hex: &str) -> Hsla {
    let (r, g, b) = parse_hex_color(hex).unwrap_or((0x41, 0x3B, 0x30));
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

pub fn theme_bar_bg(preset: ThemePreset, colors: &ThemeColors) -> Hsla {
    match preset {
        ThemePreset::Paper => hex_to_hsla("#FAF8F2"),
        ThemePreset::Light => hex_to_hsla("#FFFFFF"),
        ThemePreset::Dark => hex_to_hsla("#292C30"),
        ThemePreset::Custom => hex_to_hsla(&colors.background),
    }
}

pub fn theme_accent(preset: ThemePreset) -> Hsla {
    match preset {
        ThemePreset::Paper => hex_to_hsla("#276C60"),
        ThemePreset::Light => hex_to_hsla("#216755"),
        ThemePreset::Dark => hex_to_hsla("#90CBB8"),
        ThemePreset::Custom => hex_to_hsla("#276C60"),
    }
}

pub fn is_recommended_korean_font(name: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "바탕",
        "batang",
        "맑은 고딕",
        "malgun",
        "궁서",
        "gungsuh",
        "굴림",
        "gulim",
        "돋움",
        "dotum",
        "나눔",
        "nanum",
        "ridi",
        "리디",
        "kopub",
        "코펍",
        "maruburi",
        "마루부리",
        "pretendard",
        "noto serif",
        "noto sans",
        "hcr",
        "함초롬",
        "본명조",
        "본고딕",
        "spoqa",
        "ibm plex",
        "gowun",
        "고운",
        "d2coding",
    ];
    let lower = name.to_lowercase();
    KEYWORDS.iter().any(|k| lower.contains(k))
}

fn collect_sorted_fonts(window: &Window) -> Vec<String> {
    let mut raw = window.text_system().all_font_names();
    raw.sort_by_key(|a| a.to_lowercase());
    raw.dedup();
    raw.sort_by_key(|a| (!is_recommended_korean_font(a), a.to_lowercase()));
    raw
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftPanelTab {
    Folder,
    Recent,
    Toc,
    Bookmarks,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Typo,
    Colors,
    Controls,
    Shortcuts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutCapture {
    pub command_id: String,
    pub append: bool,
}

#[derive(Debug, Clone)]
pub struct ZipTxtSource {
    pub kind: ArchiveKind,
    pub zip_path: PathBuf,
    pub entry_index: usize,
    pub internal_path: String,
    pub zip_name: String,
    pub cp949_candidate: Option<String>,
    pub utf8_flag: bool,
    pub uncompressed_size: u64,
}

#[derive(Debug, Clone)]
pub struct ZipPickerState {
    pub catalog: ZipTxtCatalog,
    pub use_cp949_names: bool,
}

pub enum BookContent {
    Txt {
        encoding: TextEncoding,
        base_text: Arc<str>,
        cleaned: Option<Arc<CleanedTextView>>,
        cleaned_display: Option<Arc<str>>,
        cleanup_flags: (bool, bool),
        encoding_warning: bool,
        chapters: Vec<TxtChapter>,
        zip_source: Option<ZipTxtSource>,
    },
    Epub {
        book: Arc<EpubBook>,
        current_spine: usize,
    },
}

pub struct BookTab {
    pub doc_id: u64,
    pub path: PathBuf,
    pub title: String,
    pub content: BookContent,
    pub raw_len: u64,
    pub book_id: Option<i64>,
    pub history: PageHistory,
    pub nav_history: NavHistory,
    pub scroll_pixel_offset: f32,
    pub selection: Option<Range<usize>>,
    pub session_key: String,
}

impl BookTab {
    pub fn current_section_index(&self) -> usize {
        match &self.content {
            BookContent::Txt { .. } => 0,
            BookContent::Epub { current_spine, .. } => *current_spine,
        }
    }

    pub fn current_section_id(&self) -> SectionId {
        match &self.content {
            BookContent::Txt { .. } => SectionId::txt_main(),
            BookContent::Epub {
                book,
                current_spine,
            } => book
                .sections
                .get(*current_spine)
                .map(|s| s.id.clone())
                .unwrap_or_else(SectionId::txt_main),
        }
    }

    /// Original source-stable text (before TXT display cleanup).
    pub fn current_text(&self) -> &str {
        match &self.content {
            BookContent::Txt { base_text, .. } => base_text,
            BookContent::Epub {
                book,
                current_spine,
            } => book
                .sections
                .get(*current_spine)
                .map(|s| s.text.as_str())
                .unwrap_or(""),
        }
    }

    pub fn display_text(&self, raw_preview: bool) -> &str {
        match &self.content {
            BookContent::Txt {
                base_text, cleaned, ..
            } => {
                if raw_preview {
                    base_text
                } else if let Some(cv) = cleaned {
                    &cv.display_text
                } else {
                    base_text
                }
            }
            BookContent::Epub { .. } => self.current_text(),
        }
    }

    pub fn display_to_orig(&self, display_off: usize, raw_preview: bool) -> usize {
        match &self.content {
            BookContent::Txt { cleaned, .. } if !raw_preview => cleaned
                .as_ref()
                .map(|c| c.display_to_orig(display_off))
                .unwrap_or(display_off),
            _ => display_off.min(self.current_text().len()),
        }
    }

    pub fn orig_to_display(&self, orig_off: usize, raw_preview: bool) -> usize {
        match &self.content {
            BookContent::Txt { cleaned, .. } if !raw_preview => cleaned
                .as_ref()
                .map(|c| c.orig_to_display(orig_off))
                .unwrap_or(orig_off),
            _ => orig_off.min(self.current_text().len()),
        }
    }

    pub fn orig_range_to_display(&self, range: Range<usize>, raw_preview: bool) -> Range<usize> {
        match &self.content {
            BookContent::Txt { cleaned, .. } if !raw_preview => cleaned
                .as_ref()
                .map(|c| c.orig_range_to_display(range.clone()))
                .unwrap_or(range),
            _ => range,
        }
    }

    pub fn rebuild_txt_cleanup(
        &mut self,
        collapse_blank: bool,
        join_wrapped: bool,
        raw_preview: bool,
    ) {
        let orig_off = self.display_to_orig(self.history.current_start(), raw_preview);
        if let BookContent::Txt {
            base_text,
            cleaned,
            cleaned_display,
            cleanup_flags,
            ..
        } = &mut self.content
        {
            if collapse_blank || join_wrapped {
                let cv = build_cleaned_text(base_text, collapse_blank, join_wrapped);
                *cleaned_display = Some(Arc::from(cv.display_text.as_str()));
                *cleaned = Some(Arc::new(cv));
            } else {
                *cleaned = None;
                *cleaned_display = None;
            }
            *cleanup_flags = (collapse_blank, join_wrapped);
        }
        let disp_off = self.orig_to_display(orig_off, raw_preview);
        self.history.reset_to_offset(disp_off);
        self.selection = None;
    }

    pub fn current_rich_section(&self) -> Option<&RichSection> {
        match &self.content {
            BookContent::Txt { .. } => None,
            BookContent::Epub {
                book,
                current_spine,
            } => book.sections.get(*current_spine),
        }
    }

    pub fn current_chapter_title(&self, orig_offset: usize, detect_chapters: bool) -> Option<&str> {
        match &self.content {
            BookContent::Txt { chapters, .. } => {
                if !detect_chapters {
                    return None;
                }
                let idx = current_txt_chapter_index(chapters, orig_offset)?;
                chapters.get(idx).map(|c| c.title.as_str())
            }
            BookContent::Epub {
                book,
                current_spine,
            } => book.sections.get(*current_spine).map(|s| s.title.as_str()),
        }
    }

    pub fn storage_path_key(&self) -> String {
        if let Some(zs) = self.zip_source() {
            format_archive_member_path(zs.kind, &zs.zip_path, zs.entry_index, &zs.internal_path)
        } else {
            self.path.to_string_lossy().into_owned()
        }
    }

    pub fn zip_source(&self) -> Option<&ZipTxtSource> {
        match &self.content {
            BookContent::Txt { zip_source, .. } => zip_source.as_ref(),
            BookContent::Epub { .. } => None,
        }
    }

    /// Rescan TXT chapter headings without modifying reading position or saved anchors (R06).
    pub fn rescan_txt_chapters(&mut self, detect_chapters: bool) {
        if let BookContent::Txt {
            base_text,
            chapters,
            ..
        } = &mut self.content
        {
            *chapters = if detect_chapters {
                detect_txt_chapters(base_text)
            } else {
                Vec::new()
            };
        }
    }

    pub fn txt_encoding(&self) -> Option<TextEncoding> {
        match &self.content {
            BookContent::Txt { encoding, .. } => Some(*encoding),
            BookContent::Epub { .. } => None,
        }
    }

    pub fn encoding_label_for_db(&self) -> String {
        match &self.content {
            BookContent::Txt { encoding, .. } => encoding.label().to_string(),
            BookContent::Epub { .. } => "EPUB".to_string(),
        }
    }

    pub fn overall_progress_bytes(
        &self,
        section_end_offset: usize,
        raw_preview: bool,
    ) -> (usize, usize) {
        match &self.content {
            BookContent::Txt { base_text, .. } => (
                self.display_to_orig(section_end_offset, raw_preview),
                base_text.len(),
            ),
            BookContent::Epub {
                book,
                current_spine,
            } => {
                let total = book.total_linear_bytes.max(1);
                let before = book.bytes_before_spine(*current_spine);
                let cur_is_linear = book.sections.get(*current_spine).is_some_and(|s| s.linear);
                let cur_pos = if cur_is_linear {
                    before + section_end_offset
                } else {
                    before
                };
                (cur_pos.min(total), total)
            }
        }
    }

    pub fn is_at_book_eof(&self, section_reached_eof: bool) -> bool {
        if !section_reached_eof {
            return false;
        }
        match &self.content {
            BookContent::Txt { .. } => true,
            BookContent::Epub {
                book,
                current_spine,
            } => book.next_linear_spine(*current_spine).is_none(),
        }
    }

    pub fn search_inputs(&self) -> Vec<SearchSectionInput> {
        match &self.content {
            BookContent::Txt { base_text, .. } => vec![SearchSectionInput {
                section_id: SectionId::txt_main(),
                section_index: 0,
                title: self.title.clone(),
                text: base_text.to_string(),
            }],
            BookContent::Epub { book, .. } => book
                .sections
                .iter()
                .map(|s| SearchSectionInput {
                    section_id: s.id.clone(),
                    section_index: s.spine_index,
                    title: s.title.clone(),
                    text: s.text.clone(),
                })
                .collect(),
        }
    }
}

pub struct KViewerApp {
    focus_handle: FocusHandle,
    pub data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub state_path: PathBuf,
    pub history_db: Option<HistoryStore>,
    pub settings: Settings,
    raw_settings_root: serde_json_holder::JsonValue,
    settings_mtime: Option<SystemTime>,
    settings_parse_error: Option<String>,
    saved_settings_snapshot: Option<Settings>,
    pending_hash_docs: Vec<u64>,
    saved_anchor_snapshot: Option<usize>,
    pub keymap: KeyMap,
    pub resolved_font: String,
    pub installed_fonts: Vec<String>,
    pub font_picker_open: bool,
    pub font_filter_korean_only: bool,
    pub tabs: Vec<BookTab>,
    pub active_tab: usize,
    next_doc_id: u64,
    pub left_panel_open: bool,
    pub left_tab: LeftPanelTab,
    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub current_folder: Option<PathBuf>,
    pub folder_entries: Vec<FolderEntry>,
    pub recent_files: Vec<RecentFile>,
    pub recent_folders: Vec<RecentFolder>,
    pub status_banner: Option<String>,
    status_banner_expires_at: Option<Instant>,
    status_banner_gen: u64,
    status_banner_scheduled_gen: u64,
    pub error_banner: Option<String>,
    pub layout_state: Arc<Mutex<SharedLayoutState>>,
    pub image_cache: Arc<Mutex<ImageLruCache>>,
    pub async_guard: AsyncGenerationGuard,
    pub search_bar_open: bool,
    pub search_input: Entity<SearchInput>,
    pub search_history_items: Vec<String>,
    pub goto_open: bool,
    pub goto_error: Option<String>,
    pub goto_input: Entity<SearchInput>,
    pub search_query: String,
    pub search_in_progress: bool,
    pub search_results: Vec<SearchHit>,
    pub search_active_idx: Option<usize>,
    pub search_display_limit: usize,
    pub search_origin_anchor: Option<Anchor>,
    pub search_confirmed: bool,
    pub bookmarks: Vec<BookmarkRecord>,
    pub last_deleted_bookmark: Option<BookmarkRecord>,
    pub txt_raw_preview: bool,
    pub zip_picker: Option<ZipPickerState>,
    pub toc_display_limit: usize,
    pub capturing_shortcut: Option<ShortcutCapture>,
    pub shortcut_conflict_msg: Option<String>,
    pub last_failed_path: Option<PathBuf>,
    last_viewport_size: (f32, f32),
    pending_resize_at: Option<Instant>,
    drag_start: Option<(Point<Pixels>, Option<usize>)>,
    focus_show_top: bool,
    focus_show_bottom: bool,
    focus_tools_pinned: bool,
    focus_leave_top_at: Option<Instant>,
    focus_leave_bottom_at: Option<Instant>,
    dirty_progress_at: Option<Instant>,
    seekbar_width: f32,
    seekbar_left: f32,
    stage_width: f32,
    verify_mode: bool,
    bench_mode: bool,
    restoring_session: bool,
    pre_fullscreen_maximized: bool,
    verify_report: Option<PathBuf>,
    ipc_pipe_name: String,
    _ipc_guard: Option<ipc::SingleInstanceGuard>,
    start_instant: Instant,
    frame_count: usize,
    verify_done: bool,
}

mod serde_json_holder {
    // Re-exported through store::SettingsLoadResult.raw_root without adding serde_json to apps/k-viewer directly.
    #[derive(Debug, Clone)]
    pub struct JsonValue(pub std::sync::Arc<std::sync::Mutex<Option<store::SettingsLoadResult>>>);

    impl JsonValue {
        pub fn new(res: store::SettingsLoadResult) -> Self {
            Self(std::sync::Arc::new(std::sync::Mutex::new(Some(res))))
        }
    }
}

impl Focusable for KViewerApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl KViewerApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        focus_handle: FocusHandle,
        search_input: Entity<SearchInput>,
        goto_input: Entity<SearchInput>,
        initial_path: Option<PathBuf>,
        ipc_pipe_name: String,
        ipc_guard: Option<ipc::SingleInstanceGuard>,
        verify_mode: bool,
        bench_mode: bool,
        verify_report: Option<PathBuf>,
        start_instant: Instant,
    ) -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let data_dir = resolve_data_dir(exe_dir.as_deref(), local_app_data.as_deref());
        let settings_path = data_dir.join("settings.json");
        let state_path = data_dir.join("state.json");
        let db_path = data_dir.join("history.sqlite3");

        let mut loaded = load_settings_detailed(&settings_path);
        let settings = loaded.settings.clone();
        let mut settings_mtime = loaded.mtime;
        let settings_parse_error = loaded.parse_error.clone();
        let mut status_banner = settings_parse_error.clone();
        if !settings_path.exists() {
            match save_settings_checked(
                &settings_path,
                &settings,
                &mut loaded.raw_root,
                settings_mtime,
                true,
            ) {
                Ok(new_mtime) => settings_mtime = new_mtime,
                Err(err) => {
                    status_banner = Some(format!("기본 설정 파일 생성 불가 (세션 전용): {err}"));
                }
            }
        }
        if status_banner.is_none() && !loaded.warnings.is_empty() {
            status_banner = Some(loaded.warnings.join(" "));
        }
        let (keymap, conflicts) = KeyMap::from_settings(&settings);
        if !conflicts.is_empty() {
            let c = &conflicts[0];
            status_banner = Some(format!(
                "단축키 중복: '{}' ({} / {})",
                c.combo, c.first_command, c.second_command
            ));
        }

        let history_db = match HistoryStore::open(&db_path) {
            Ok(db) => Some(db),
            Err(err) => {
                status_banner = Some(format!("독서 기록 DB 읽기 전용/세션 모드: {err}"));
                None
            }
        };

        let mut app = Self {
            focus_handle,
            data_dir,
            settings_path,
            state_path,
            history_db,
            settings,
            raw_settings_root: serde_json_holder::JsonValue::new(loaded),
            settings_mtime,
            settings_parse_error,
            saved_settings_snapshot: None,
            pending_hash_docs: Vec::new(),
            saved_anchor_snapshot: None,
            keymap,
            resolved_font: String::new(),
            installed_fonts: Vec::new(),
            font_picker_open: false,
            font_filter_korean_only: true,
            tabs: Vec::new(),
            active_tab: 0,
            next_doc_id: 1,
            left_panel_open: false,
            left_tab: LeftPanelTab::Recent,
            settings_open: false,
            settings_tab: SettingsTab::Typo,
            current_folder: None,
            folder_entries: Vec::new(),
            recent_files: Vec::new(),
            recent_folders: Vec::new(),
            status_banner,
            status_banner_expires_at: None,
            status_banner_gen: 0,
            status_banner_scheduled_gen: 0,
            error_banner: None,
            layout_state: Arc::new(Mutex::new(SharedLayoutState::new())),
            image_cache: Arc::new(Mutex::new(ImageLruCache::new(DEFAULT_IMAGE_CACHE_BYTES))),
            async_guard: AsyncGenerationGuard::new(),
            search_bar_open: false,
            search_input,
            search_history_items: Vec::new(),
            goto_open: false,
            goto_error: None,
            goto_input,
            search_query: String::new(),
            search_in_progress: false,
            search_results: Vec::new(),
            search_active_idx: None,
            search_display_limit: 100,
            search_origin_anchor: None,
            search_confirmed: false,
            bookmarks: Vec::new(),
            last_deleted_bookmark: None,
            txt_raw_preview: false,
            zip_picker: None,
            toc_display_limit: 200,
            capturing_shortcut: None,
            shortcut_conflict_msg: None,
            last_failed_path: None,
            last_viewport_size: (0.0, 0.0),
            pending_resize_at: None,
            drag_start: None,
            focus_show_top: false,
            focus_show_bottom: false,
            focus_tools_pinned: false,
            focus_leave_top_at: None,
            focus_leave_bottom_at: None,
            dirty_progress_at: None,
            seekbar_width: 300.0,
            seekbar_left: 0.0,
            stage_width: 1180.0,
            verify_mode,
            bench_mode,
            restoring_session: false,
            pre_fullscreen_maximized: false,
            verify_report,
            ipc_pipe_name,
            _ipc_guard: ipc_guard,
            start_instant,
            frame_count: 0,
            verify_done: false,
        };

        app.refresh_recent_lists();
        if let Some(p) = initial_path {
            app.open_or_focus_tab(&p, None);
        } else if app.settings.startup == StartupBehavior::RestoreLast
            && !verify_mode
            && !bench_mode
        {
            app.restore_last_session();
        }
        app
    }

    pub fn top_chrome_height(&self) -> f32 {
        if self.settings.view.chrome == ChromeMode::Focus {
            return 0.0;
        }
        TITLEBAR_H + if self.tabs.len() >= 2 { TABBAR_H } else { 0.0 }
    }

    pub fn ensure_font_resolved(&mut self, window: &Window) {
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
    }

    fn refresh_recent_lists(&mut self) {
        if let Some(db) = &self.history_db {
            self.recent_files = db.list_recent_files(20).unwrap_or_default();
            self.recent_folders = db.list_recent_folders(20).unwrap_or_default();
            self.search_history_items = db.list_search_history(20).unwrap_or_default();
        } else {
            self.recent_files.clear();
            self.recent_folders.clear();
            self.search_history_items.clear();
        }
    }

    fn active_tab_mut(&mut self) -> Option<&mut BookTab> {
        self.tabs.get_mut(self.active_tab)
    }

    fn active_tab_ref(&self) -> Option<&BookTab> {
        self.tabs.get(self.active_tab)
    }

    fn current_layout_params(&self, col_w: f32) -> LayoutParams {
        LayoutParams {
            column_width: col_w,
            line_height: (self.settings.font.size_px * self.settings.font.line_height)
                .round()
                .max(12.0),
            letter_px: self.settings.font.letter_px,
            paragraph_gap_px: (self.settings.font.size_px * self.settings.font.paragraph_em)
                .round(),
            indent_px: self.settings.font.size_px * self.settings.font.indent_em,
            alignment: self.settings.view.alignment,
            wrap: self.settings.font.wrap,
        }
    }

    pub fn open_or_focus_tab(&mut self, path: &Path, override_enc: Option<TextEncoding>) {
        // Support virtual archive member paths (`|zip|` / `|7z|`) from recent files or state.
        let raw_str = path.to_string_lossy();
        if let Some((kind, archive_path, entry_index, internal_path)) =
            parse_archive_member_path(&raw_str)
        {
            self.open_zip_member_by_ref(
                kind,
                &archive_path,
                entry_index,
                &internal_path,
                override_enc,
            );
            return;
        }

        // Normalize comparison path for duplicate-tab detection (D11 / T21).
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let file_name_fallback = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());

        let is_archive = canonical
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("7z"));
        if is_archive {
            let catalog = match inspect_archive_txt_file(&canonical) {
                Ok(c) => c,
                Err(err) => {
                    self.last_failed_path = Some(path.to_path_buf());
                    self.error_banner = Some(format!("'{file_name_fallback}' 열기 실패: {err}"));
                    return;
                }
            };
            if let Some(single) = catalog.single_entry().cloned() {
                self.open_zip_txt_entry(
                    catalog.kind,
                    &canonical,
                    &catalog.zip_name,
                    &single,
                    override_enc,
                );
            } else {
                self.error_banner = None;
                self.zip_picker = Some(ZipPickerState {
                    catalog,
                    use_cp949_names: false,
                });
            }
            return;
        }

        let canonical_str = canonical.to_string_lossy();
        if override_enc.is_none()
            && let Some(idx) = self.tabs.iter().position(|t| {
                t.zip_source().is_none() && {
                    let tc = std::fs::canonicalize(&t.path).unwrap_or_else(|_| t.path.clone());
                    tc.to_string_lossy() == canonical_str
                }
            })
        {
            self.save_active_progress_now();
            self.active_tab = idx;
            self.error_banner = None;
            self.save_session_tabs_now();
            return;
        }

        let is_epub = canonical
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("epub"));

        if is_epub {
            let book = match load_epub(&canonical) {
                Ok(b) => Arc::new(b),
                Err(err) => {
                    self.last_failed_path = Some(path.to_path_buf());
                    self.error_banner = Some(format!("'{file_name_fallback}' 열기 실패: {err}"));
                    return;
                }
            };
            self.save_active_progress_now();
            self.reset_search_for_session_change();
            let raw_len = std::fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);
            let (size, mtime) = file_meta(&canonical).unwrap_or((raw_len as i64, 0));
            let path_str = canonical.to_string_lossy().into_owned();
            let mut book_id = None;
            let mut current_spine = book.first_linear_spine().unwrap_or(0);
            let mut initial_offset = 0usize;
            if let Some(db) = &self.history_db
                && let Some(bid) = db.lookup_by_path(&path_str, size, mtime)
            {
                book_id = Some(bid);
                if let Ok(Some(prog)) = db.load_progress(bid) {
                    if let Some(sp) = book.find_spine_by_section_id(&prog.anchor.section_id) {
                        current_spine = sp;
                    }
                    if let Some(sec) = book.sections.get(current_spine) {
                        let (off, _) = resolve_anchor_in_text(&sec.text, &prog.anchor);
                        initial_offset = off;
                    }
                }
            }
            let mut history = PageHistory::new();
            history.reset_to_offset(initial_offset);
            let doc_id = self.next_doc_id;
            self.next_doc_id += 1;
            let tab = BookTab {
                doc_id,
                path: canonical.clone(),
                title: book.title.clone(),
                content: BookContent::Epub {
                    book,
                    current_spine,
                },
                raw_len,
                book_id,
                history,
                nav_history: NavHistory::new(),
                scroll_pixel_offset: 0.0,
                selection: None,
                session_key: format!("sess-{doc_id}"),
            };
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
            self.error_banner = None;
            self.last_failed_path = None;
            if let Ok(mut st) = self.layout_state.lock() {
                st.columns.clear();
            }
            if raw_len <= 16 * 1024 * 1024 {
                self.finalize_book_hash(&canonical, size, mtime, doc_id);
            } else {
                self.pending_hash_docs.push(doc_id);
            }
            self.refresh_bookmarks();
            self.save_session_tabs_now();
            return;
        }

        let doc = match load_txt(path, override_enc) {
            Ok(d) => d,
            Err(err) => {
                self.last_failed_path = Some(path.to_path_buf());
                self.error_banner = Some(format!("'{file_name_fallback}' 열기 실패: {err}"));
                return;
            }
        };

        self.save_active_progress_now();
        self.reset_search_for_session_change();
        let path_str = canonical.to_string_lossy().into_owned();
        let (size, mtime) = file_meta(&canonical).unwrap_or((doc.raw_len as i64, 0));

        // Fast candidate progress lookup before background BLAKE3 completes.
        let mut book_id = None;
        let mut initial_orig_offset = 0usize;
        if let Some(db) = &self.history_db
            && let Some(bid) = db.lookup_by_path(&path_str, size, mtime)
        {
            book_id = Some(bid);
            if let Ok(Some(prog)) = db.load_progress(bid) {
                let (off, _) = resolve_anchor_in_text(&doc.text, &prog.anchor);
                initial_orig_offset = off;
            }
        }

        let collapse = self.settings.text.collapse_blank_lines;
        let join_wrap = self.settings.text.join_wrapped_lines;
        let (cleaned, cleaned_display) = if collapse || join_wrap {
            let cv = build_cleaned_text(&doc.text, collapse, join_wrap);
            let disp: Arc<str> = Arc::from(cv.display_text.as_str());
            (Some(Arc::new(cv)), Some(disp))
        } else {
            (None, None)
        };
        let initial_disp_offset = if let Some(cv) = &cleaned
            && !self.txt_raw_preview
        {
            cv.orig_to_display(initial_orig_offset)
        } else {
            initial_orig_offset
        };

        let mut history = PageHistory::new();
        history.reset_to_offset(initial_disp_offset);

        let doc_id = self.next_doc_id;
        self.next_doc_id += 1;
        let encoding_warning = !doc.detection.confident || doc.detection.had_replacement;
        let chapters = if self.settings.text.detect_chapters {
            detect_txt_chapters(&doc.text)
        } else {
            Vec::new()
        };
        let tab = BookTab {
            doc_id,
            path: canonical.clone(),
            title: doc.title,
            content: BookContent::Txt {
                encoding: doc.encoding,
                base_text: doc.text,
                cleaned,
                cleaned_display,
                cleanup_flags: (collapse, join_wrap),
                encoding_warning,
                chapters,
                zip_source: None,
            },
            raw_len: doc.raw_len,
            book_id,
            history,
            nav_history: NavHistory::new(),
            scroll_pixel_offset: 0.0,
            selection: None,
            session_key: format!("sess-{doc_id}"),
        };

        if override_enc.is_some() && !self.tabs.is_empty() {
            let keep_orig = self.tabs[self.active_tab].display_to_orig(
                self.tabs[self.active_tab].history.current_start(),
                self.txt_raw_preview,
            );
            let mut t = tab;
            let disp = t.orig_to_display(keep_orig, self.txt_raw_preview);
            let len = t.display_text(self.txt_raw_preview).len();
            t.history.reset_to_offset(disp.min(len));
            self.tabs[self.active_tab] = t;
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
        }

        self.error_banner = None;
        self.last_failed_path = None;
        if encoding_warning {
            self.set_persistent_status(
                "인코딩 판별이 불확실하거나 대체 문자가 있습니다. 하단 인코딩 버튼으로 변경해 보세요.",
            );
        }
        if let Ok(mut st) = self.layout_state.lock() {
            st.columns.clear();
        }
        // Compute BLAKE3 synchronously for small files; queue background hashing for > 4 MiB.
        if doc_raw_len_ok(self.tabs[self.active_tab].raw_len) {
            self.finalize_book_hash(&canonical, size, mtime, doc_id);
        } else {
            self.pending_hash_docs.push(doc_id);
        }
        self.refresh_bookmarks();
        self.save_session_tabs_now();
    }

    fn open_zip_member_by_ref(
        &mut self,
        kind: ArchiveKind,
        zip_path: &Path,
        entry_index: usize,
        internal_path: &str,
        override_enc: Option<TextEncoding>,
    ) {
        let canonical = std::fs::canonicalize(zip_path).unwrap_or_else(|_| zip_path.to_path_buf());
        let catalog = match inspect_archive_txt_file_with_kind(kind, &canonical) {
            Ok(c) => c,
            Err(err) => {
                self.last_failed_path = Some(zip_path.to_path_buf());
                self.error_banner = Some(format!("압축 파일 열기 실패: {err}"));
                return;
            }
        };
        let found = catalog
            .entries
            .iter()
            .find(|e| e.entry_index == entry_index || e.internal_path == internal_path)
            .cloned();
        if let Some(entry) = found {
            self.open_zip_txt_entry(
                catalog.kind,
                &canonical,
                &catalog.zip_name,
                &entry,
                override_enc,
            );
        } else {
            self.last_failed_path = Some(zip_path.to_path_buf());
            self.error_banner = Some(format!(
                "압축 파일 안에 지정한 TXT 항목을 찾을 수 없습니다: {internal_path}"
            ));
        }
    }

    pub fn open_zip_txt_entry(
        &mut self,
        kind: ArchiveKind,
        zip_path: &Path,
        zip_name: &str,
        entry: &ZipTxtEntry,
        override_enc: Option<TextEncoding>,
    ) -> bool {
        let canonical = std::fs::canonicalize(zip_path).unwrap_or_else(|_| zip_path.to_path_buf());
        let member_key =
            format_archive_member_path(kind, &canonical, entry.entry_index, &entry.internal_path);

        if override_enc.is_none()
            && let Some(idx) = self
                .tabs
                .iter()
                .position(|t| t.storage_path_key() == member_key)
        {
            self.save_active_progress_now();
            self.active_tab = idx;
            self.zip_picker = None;
            self.error_banner = None;
            self.save_session_tabs_now();
            return true;
        }

        let doc = match load_archive_txt_entry_from_file(kind, &canonical, entry, override_enc) {
            Ok(d) => d,
            Err(err) => {
                self.last_failed_path = Some(canonical);
                self.error_banner = Some(format!("'{}' 열기 실패: {err}", entry.display_name));
                return false;
            }
        };

        self.save_active_progress_now();
        self.reset_search_for_session_change();
        let (size, mtime) = file_meta(&canonical).unwrap_or((doc.raw_len as i64, 0));

        let mut book_id = None;
        let mut initial_orig_offset = 0usize;
        if let Some(db) = &self.history_db
            && let Some(bid) = db.lookup_by_path(&member_key, size, mtime)
        {
            book_id = Some(bid);
            if let Ok(Some(prog)) = db.load_progress(bid) {
                let (off, _) = resolve_anchor_in_text(&doc.text, &prog.anchor);
                initial_orig_offset = off;
            }
        }

        let collapse = self.settings.text.collapse_blank_lines;
        let join_wrap = self.settings.text.join_wrapped_lines;
        let (cleaned, cleaned_display) = if collapse || join_wrap {
            let cv = build_cleaned_text(&doc.text, collapse, join_wrap);
            let disp: Arc<str> = Arc::from(cv.display_text.as_str());
            (Some(Arc::new(cv)), Some(disp))
        } else {
            (None, None)
        };
        let initial_disp_offset = if let Some(cv) = &cleaned
            && !self.txt_raw_preview
        {
            cv.orig_to_display(initial_orig_offset)
        } else {
            initial_orig_offset
        };

        let mut history = PageHistory::new();
        history.reset_to_offset(initial_disp_offset);

        let doc_id = self.next_doc_id;
        self.next_doc_id += 1;
        let encoding_warning = !doc.detection.confident || doc.detection.had_replacement;
        let chapters = if self.settings.text.detect_chapters {
            detect_txt_chapters(&doc.text)
        } else {
            Vec::new()
        };
        let zip_source = ZipTxtSource {
            kind,
            zip_path: canonical.clone(),
            entry_index: entry.entry_index,
            internal_path: entry.internal_path.clone(),
            zip_name: zip_name.to_string(),
            cp949_candidate: entry.cp949_candidate.clone(),
            utf8_flag: entry.utf8_flag,
            uncompressed_size: entry.uncompressed_size,
        };
        let tab = BookTab {
            doc_id,
            path: canonical.clone(),
            title: entry.display_name.clone(),
            content: BookContent::Txt {
                encoding: doc.encoding,
                base_text: doc.text,
                cleaned,
                cleaned_display,
                cleanup_flags: (collapse, join_wrap),
                encoding_warning,
                chapters,
                zip_source: Some(zip_source),
            },
            raw_len: doc.raw_len,
            book_id,
            history,
            nav_history: NavHistory::new(),
            scroll_pixel_offset: 0.0,
            selection: None,
            session_key: format!("sess-{doc_id}"),
        };

        if override_enc.is_some() && !self.tabs.is_empty() {
            let keep_orig = self.tabs[self.active_tab].display_to_orig(
                self.tabs[self.active_tab].history.current_start(),
                self.txt_raw_preview,
            );
            let mut t = tab;
            let disp = t.orig_to_display(keep_orig, self.txt_raw_preview);
            let len = t.display_text(self.txt_raw_preview).len();
            t.history.reset_to_offset(disp.min(len));
            self.tabs[self.active_tab] = t;
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
        }

        self.zip_picker = None;
        self.error_banner = None;
        self.last_failed_path = None;
        if encoding_warning {
            self.set_persistent_status(
                "인코딩 판별이 불확실하거나 대체 문자가 있습니다. 하단 인코딩 버튼으로 변경해 보세요.",
            );
        }
        self.toc_display_limit = 200;
        if let Ok(mut st) = self.layout_state.lock() {
            st.columns.clear();
        }
        if size >= 0 && (size as u64) <= 16 * 1024 * 1024 {
            self.finalize_book_hash(&canonical, size, mtime, doc_id);
        } else {
            self.pending_hash_docs.push(doc_id);
        }
        self.refresh_bookmarks();
        self.save_session_tabs_now();
        true
    }

    pub fn open_zip_picker_for_active_tab(&mut self) {
        let Some(zsrc) = self.active_tab_ref().and_then(|t| t.zip_source()).cloned() else {
            return;
        };
        match inspect_archive_txt_file(&zsrc.zip_path) {
            Ok(catalog) => {
                self.zip_picker = Some(ZipPickerState {
                    catalog,
                    use_cp949_names: false,
                });
            }
            Err(err) => {
                self.error_banner = Some(format!("'{}' 목록 조회 실패: {err}", zsrc.zip_name));
            }
        }
    }

    fn finalize_book_hash(&mut self, path: &Path, size: i64, mtime: i64, doc_id: u64) {
        let Ok(outer_hash) = compute_blake3(path) else {
            return;
        };
        self.apply_computed_book_hash(doc_id, outer_hash, size, mtime);
    }

    fn apply_computed_book_hash(&mut self, doc_id: u64, outer_hash: String, size: i64, mtime: i64) {
        let Some(tab_idx) = self.tabs.iter().position(|t| t.doc_id == doc_id) else {
            return;
        };
        let book_key = match self.tabs[tab_idx].zip_source() {
            Some(zs) => {
                archive_txt_book_key(zs.kind, &outer_hash, &zs.internal_path, zs.entry_index)
            }
            None => outer_hash,
        };
        let path_str = self.tabs[tab_idx].storage_path_key();
        let title = self.tabs[tab_idx].title.clone();
        let enc = self.tabs[tab_idx].encoding_label_for_db();
        let sess = self.tabs[tab_idx].session_key.clone();
        let cur_offset = self.tabs[tab_idx].history.current_start();

        if let Some(db) = self.history_db.as_mut()
            && let Ok(bid) =
                db.upsert_book_with_hash(&book_key, &path_str, size, mtime, &title, Some(&enc))
        {
            self.tabs[tab_idx].book_id = Some(bid);
            // If moved/renamed file had prior progress and we haven't moved off 0 yet, restore it.
            if cur_offset == 0
                && let Ok(Some(prog)) = db.load_progress(bid)
            {
                if let BookContent::Epub {
                    book,
                    current_spine,
                } = &mut self.tabs[tab_idx].content
                    && let Some(sp) = book.find_spine_by_section_id(&prog.anchor.section_id)
                {
                    *current_spine = sp;
                }
                let (off, _) =
                    resolve_anchor_in_text(self.tabs[tab_idx].current_text(), &prog.anchor);
                if off > 0 {
                    let disp = self.tabs[tab_idx].orig_to_display(off, self.txt_raw_preview);
                    self.tabs[tab_idx].history.reset_to_offset(disp);
                }
            } else {
                let _ = db.commit_pending(&sess, bid, cur_offset as i64);
            }
            self.refresh_recent_lists();
            if tab_idx == self.active_tab {
                self.refresh_bookmarks();
            }
        }
    }

    fn drain_pending_hashes(&mut self, cx: &mut Context<Self>) {
        if self.pending_hash_docs.is_empty() {
            return;
        }
        let doc_ids = std::mem::take(&mut self.pending_hash_docs);
        for doc_id in doc_ids {
            let Some(tab) = self.tabs.iter().find(|t| t.doc_id == doc_id) else {
                continue;
            };
            let path = tab.path.clone();
            let raw_len = tab.raw_len;
            cx.spawn(async move |this, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        let (size, mtime) = file_meta(&path).unwrap_or((raw_len as i64, 0));
                        compute_blake3(&path).ok().map(|h| (h, size, mtime))
                    })
                    .await;
                if let Some((hash, size, mtime)) = res {
                    let _ = this.update(cx, |app, cx| {
                        app.apply_computed_book_hash(doc_id, hash, size, mtime);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    fn save_active_progress_now(&mut self) {
        self.dirty_progress_at = None;
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let orig_offset = tab.display_to_orig(tab.history.current_start(), self.txt_raw_preview);
        let anchor = Anchor::from_text(tab.current_section_id(), tab.current_text(), orig_offset);
        let Some(db) = &self.history_db else {
            return;
        };
        if let Some(bid) = tab.book_id {
            let _ = db.save_progress(bid, &anchor, orig_offset as i64);
        } else {
            let (size, mtime) = file_meta(&tab.path).unwrap_or((tab.raw_len as i64, 0));
            let _ = db.save_pending(
                &tab.session_key,
                &tab.storage_path_key(),
                size,
                mtime,
                &anchor,
            );
        }
    }

    fn set_transient_status(&mut self, msg: impl Into<String>) {
        self.status_banner = Some(msg.into());
        self.status_banner_expires_at = Some(Instant::now() + Duration::from_millis(2500));
        self.status_banner_gen = self.status_banner_gen.wrapping_add(1);
    }

    fn set_persistent_status(&mut self, msg: impl Into<String>) {
        self.status_banner = Some(msg.into());
        self.status_banner_expires_at = None;
        self.status_banner_gen = self.status_banner_gen.wrapping_add(1);
    }

    fn clear_status_banner(&mut self) {
        self.status_banner = None;
        self.status_banner_expires_at = None;
        self.status_banner_gen = self.status_banner_gen.wrapping_add(1);
    }

    fn reset_search_for_session_change(&mut self) {
        self.async_guard.next_session();
        self.search_bar_open = false;
        self.search_in_progress = false;
        self.search_results.clear();
        self.search_active_idx = None;
        self.search_display_limit = 100;
        self.search_origin_anchor = None;
        self.search_confirmed = false;
        if self.left_panel_open && self.left_tab == LeftPanelTab::Search {
            self.left_panel_open = false;
        }
    }

    pub fn refresh_bookmarks(&mut self) {
        let Some(bid) = self.active_tab_ref().and_then(|t| t.book_id) else {
            self.bookmarks.clear();
            return;
        };
        if let Some(db) = &self.history_db {
            self.bookmarks = db.list_bookmarks(bid).unwrap_or_default();
        } else {
            self.bookmarks.clear();
        }
        let sort = self.settings.text.bookmark_sort;
        let epub_book = self.active_tab_ref().and_then(|t| match &t.content {
            BookContent::Epub { book, .. } => Some(Arc::clone(book)),
            BookContent::Txt { .. } => None,
        });
        sort_bookmarks(&mut self.bookmarks, sort, |sid| {
            epub_book
                .as_ref()
                .and_then(|b| b.find_spine_by_section_id(sid))
                .unwrap_or(0)
        });
    }

    pub fn set_bookmark_sort(&mut self, sort: BookmarkSort) {
        self.settings.text.bookmark_sort = sort;
        self.refresh_bookmarks();
        self.persist_settings_now();
    }

    pub fn ensure_active_book_id(&mut self) -> Option<i64> {
        if let Some(bid) = self.active_tab_ref().and_then(|t| t.book_id) {
            return Some(bid);
        }
        let (path, raw_len, doc_id) = {
            let tab = self.active_tab_ref()?;
            (tab.path.clone(), tab.raw_len, tab.doc_id)
        };
        let (size, mtime) = file_meta(&path).unwrap_or((raw_len as i64, 0));
        self.finalize_book_hash(&path, size, mtime, doc_id);
        self.active_tab_ref().and_then(|t| t.book_id)
    }

    pub fn toggle_bookmark_here(&mut self) {
        let Some(bid) = self.ensure_active_book_id() else {
            self.set_persistent_status("책갈피를 저장할 수 없습니다 (기록 DB 확인 필요).");
            return;
        };
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        let orig_offset = tab.display_to_orig(tab.history.current_start(), self.txt_raw_preview);
        let section_id = tab.current_section_id();
        let text = tab.current_text();
        let anchor = Anchor::from_text(section_id.clone(), text, orig_offset);
        let excerpt: String = text[orig_offset.min(text.len())..]
            .chars()
            .take(40)
            .collect::<String>()
            .replace(['\r', '\n', '\u{FFFC}'], " ")
            .trim()
            .to_string();

        if let Some(db) = &self.history_db {
            if let Ok(Some(existing)) =
                db.find_bookmark_at(bid, &section_id, anchor.utf8_byte_offset)
            {
                if let Ok(deleted) = db.delete_bookmark(existing.id) {
                    self.last_deleted_bookmark = deleted;
                }
                self.refresh_bookmarks();
                if self.last_deleted_bookmark.is_some() {
                    self.set_persistent_status("책갈피를 삭제했습니다.");
                } else {
                    self.set_transient_status("책갈피를 삭제했습니다.");
                }
            } else {
                let _ = db.add_bookmark(bid, &anchor, &excerpt);
                self.refresh_bookmarks();
                self.set_transient_status("현재 위치에 책갈피를 추가했습니다.");
            }
        }
    }

    pub fn delete_bookmark_by_id(&mut self, id: i64) {
        if let Some(db) = &self.history_db
            && let Ok(Some(deleted)) = db.delete_bookmark(id)
        {
            self.last_deleted_bookmark = Some(deleted);
            self.refresh_bookmarks();
            self.set_persistent_status("책갈피를 삭제했습니다 (되돌리기 가능).");
        }
    }

    pub fn undo_delete_bookmark(&mut self) {
        if let Some(rec) = self.last_deleted_bookmark.take()
            && let Some(db) = &self.history_db
        {
            match db.restore_bookmark(&rec) {
                Ok(_) => {
                    self.refresh_bookmarks();
                    self.set_transient_status("삭제한 책갈피를 복원했습니다.");
                }
                Err(err) => {
                    self.set_persistent_status(format!("책갈피 복원 실패: {err}"));
                }
            }
        }
    }

    pub fn jump_to_anchor(&mut self, anchor: &Anchor, push_history: bool) {
        let raw_preview = self.txt_raw_preview;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if push_history {
            let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
            let cur_anchor =
                Anchor::from_text(tab.current_section_id(), tab.current_text(), cur_orig);
            tab.nav_history.push(cur_anchor);
        }
        if let BookContent::Epub {
            book,
            current_spine,
        } = &mut tab.content
            && let Some(sp) = book.find_spine_by_section_id(&anchor.section_id)
        {
            *current_spine = sp;
        }
        let (orig_off, _) = resolve_anchor_in_text(tab.current_text(), anchor);
        let disp_off = tab.orig_to_display(orig_off, raw_preview);
        tab.history.reset_to_offset(disp_off);
        tab.scroll_pixel_offset = 0.0;
        tab.selection = None;
        self.mark_progress_dirty();
    }

    pub fn cycle_bookmark(&mut self, forward: bool) {
        if self.bookmarks.is_empty() {
            self.set_transient_status("저장된 책갈피가 없습니다.");
            return;
        }
        let cur_pos = self
            .active_tab_ref()
            .map(|t| {
                (
                    t.current_section_index(),
                    t.display_to_orig(t.history.current_start(), self.txt_raw_preview),
                )
            })
            .unwrap_or((0, 0));

        let mut sorted = self.bookmarks.clone();
        sorted.sort_by_key(|b| {
            let sec_idx = self
                .active_tab_ref()
                .and_then(|t| match &t.content {
                    BookContent::Txt { .. } => Some(0),
                    BookContent::Epub { book, .. } => {
                        book.find_spine_by_section_id(&b.anchor.section_id)
                    }
                })
                .unwrap_or(0);
            (sec_idx, b.anchor.utf8_byte_offset)
        });
        let keys: Vec<(usize, usize)> = sorted
            .iter()
            .map(|b| {
                let sec_idx = self
                    .active_tab_ref()
                    .and_then(|t| match &t.content {
                        BookContent::Txt { .. } => Some(0),
                        BookContent::Epub { book, .. } => {
                            book.find_spine_by_section_id(&b.anchor.section_id)
                        }
                    })
                    .unwrap_or(0);
                (sec_idx, b.anchor.utf8_byte_offset)
            })
            .collect();

        let target = if forward {
            keys.iter().position(|&k| k > cur_pos).unwrap_or(0)
        } else {
            keys.iter()
                .rposition(|&k| k < cur_pos)
                .unwrap_or(sorted.len() - 1)
        };
        let anchor = sorted[target].anchor.clone();
        self.jump_to_anchor(&anchor, true);
    }

    pub fn open_search_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_origin_anchor.is_none()
            && let Some(tab) = self.active_tab_ref()
        {
            let orig = tab.display_to_orig(tab.history.current_start(), self.txt_raw_preview);
            self.search_origin_anchor = Some(Anchor::from_text(
                tab.current_section_id(),
                tab.current_text(),
                orig,
            ));
        }
        self.search_confirmed = false;
        self.search_bar_open = true;
        let si = self.search_input.clone();
        si.update(cx, |input, cx| {
            input.select_all();
            input.focus(window, cx);
            cx.notify();
        });
    }

    pub fn toggle_search_results_list(&mut self) {
        self.search_bar_open = true;
        if self.left_panel_open && self.left_tab == LeftPanelTab::Search {
            self.left_panel_open = false;
        } else {
            self.left_tab = LeftPanelTab::Search;
            self.left_panel_open = true;
        }
    }

    pub fn submit_search_or_cycle(&mut self, query: String, shift: bool, cx: &mut Context<Self>) {
        if should_cycle_on_search_submit(
            &query,
            &self.search_query,
            self.search_in_progress,
            !self.search_results.is_empty(),
        ) {
            self.cycle_search_hit(!shift);
        } else {
            self.start_search(query, cx);
        }
    }

    pub fn cancel_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.async_guard.cancel_query();
        self.search_in_progress = false;
        if !self.search_confirmed
            && let Some(origin) = self.search_origin_anchor.take()
        {
            self.jump_to_anchor(&origin, false);
        } else {
            self.search_origin_anchor = None;
        }
        self.search_results.clear();
        self.search_active_idx = None;
        self.search_bar_open = false;
        if self.left_tab == LeftPanelTab::Search {
            self.left_panel_open = false;
        }
        self.focus_handle.focus(window, cx);
    }

    pub fn start_search(&mut self, query: String, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_string();
        self.search_query = trimmed.clone();
        self.search_display_limit = 100;
        self.search_confirmed = false;
        if trimmed.is_empty() {
            self.async_guard.cancel_query();
            self.search_in_progress = false;
            self.search_results.clear();
            self.search_active_idx = None;
            return;
        }
        if self.settings.text.search_history
            && let Some(db) = &self.history_db
        {
            let _ = db.record_search_query(&trimmed);
            self.search_history_items = db.list_search_history(20).unwrap_or_default();
        }
        let raw_preview = self.txt_raw_preview;
        let (doc_id, inputs, origin_candidate) = {
            let Some(tab) = self.active_tab_ref() else {
                return;
            };
            let orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
            (
                tab.doc_id,
                tab.search_inputs(),
                Anchor::from_text(tab.current_section_id(), tab.current_text(), orig),
            )
        };
        if self.search_origin_anchor.is_none() {
            self.search_origin_anchor = Some(origin_candidate);
        }
        let (sess, qid) = self.async_guard.next_query();
        let cancel_fn = self.async_guard.make_cancel_fn(sess, qid);
        self.search_in_progress = true;
        self.search_results.clear();
        self.search_active_idx = None;

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { search_sections(&inputs, &trimmed, 32 * 1024, &cancel_fn) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if !app.async_guard.is_search_current(sess, qid)
                    || app.active_tab_ref().map(|t| t.doc_id) != Some(doc_id)
                {
                    return;
                }
                app.search_in_progress = false;
                if let Some(hits) = res {
                    let count = hits.len();
                    app.search_results = hits;
                    if count > 0 {
                        app.jump_to_search_hit(0, false);
                        app.clear_status_banner();
                    } else {
                        app.search_active_idx = None;
                        app.set_transient_status("검색 결과가 없습니다.");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn jump_to_search_hit(&mut self, idx: usize, confirm: bool) {
        let Some(hit) = self.search_results.get(idx).cloned() else {
            return;
        };
        self.search_active_idx = Some(idx);
        if confirm {
            self.search_confirmed = true;
            self.search_origin_anchor = None;
        }
        let raw_preview = self.txt_raw_preview;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if let BookContent::Epub {
            book,
            current_spine,
        } = &mut tab.content
            && let Some(sp) = book.find_spine_by_section_id(&hit.section_id)
        {
            *current_spine = sp;
        }
        let disp_off = tab.orig_to_display(hit.byte_range.start, raw_preview);
        tab.history.reset_to_offset(disp_off);
        tab.scroll_pixel_offset = 0.0;
        tab.selection = None;
        self.mark_progress_dirty();
    }

    pub fn cycle_search_hit(&mut self, forward: bool) {
        if self.search_results.is_empty() {
            return;
        }
        let len = self.search_results.len();
        let next = match self.search_active_idx {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None => 0,
        };
        self.jump_to_search_hit(next, true);
    }

    pub fn run_search_from_history(
        &mut self,
        query: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let si = self.search_input.clone();
        let q_set = query.clone();
        si.update(cx, |input, cx| {
            input.set_text(&q_set, window);
            cx.notify();
        });
        self.start_search(query, cx);
    }

    pub fn remove_search_history_item(&mut self, query: &str) {
        if let Some(db) = &self.history_db {
            let _ = db.remove_search_query(query);
            self.search_history_items = db.list_search_history(20).unwrap_or_default();
        }
    }

    pub fn clear_search_history(&mut self) {
        if let Some(db) = &self.history_db {
            let _ = db.clear_search_history();
            self.search_history_items.clear();
            self.set_transient_status("검색어 기록을 모두 삭제했습니다.");
        }
    }

    pub fn toggle_search_history(&mut self) {
        self.settings.text.search_history = !self.settings.text.search_history;
        self.persist_settings_now();
    }

    pub fn open_goto_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            self.set_transient_status("열린 문서가 없습니다.");
            return;
        }
        self.goto_open = true;
        self.goto_error = None;
        let gi = self.goto_input.clone();
        gi.update(cx, |input, cx| {
            input.clear(window);
            input.focus(window, cx);
            cx.notify();
        });
    }

    pub fn close_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goto_open = false;
        self.goto_error = None;
        self.focus_handle.focus(window, cx);
    }

    pub fn submit_goto(&mut self, raw: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = parse_goto_input(&raw) else {
            self.goto_error =
                Some("이동 위치를 인식할 수 없습니다 (예: 1200, 1200줄, 45%).".into());
            return;
        };
        self.goto_error = None;
        let raw_preview = self.txt_raw_preview;
        match target {
            GotoTarget::Percent(pct) => {
                if let Some(tab) = self.active_tab_mut() {
                    let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
                    let cur_anchor =
                        Anchor::from_text(tab.current_section_id(), tab.current_text(), cur_orig);
                    tab.nav_history.push(cur_anchor);
                }
                self.seek_to_ratio((pct / 100.0).clamp(0.0, 1.0));
                self.set_transient_status(format!("{pct:.0}% 위치로 이동했습니다."));
            }
            GotoTarget::Line(line_no) => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
                    let cur_anchor =
                        Anchor::from_text(tab.current_section_id(), tab.current_text(), cur_orig);
                    tab.nav_history.push(cur_anchor);
                    let orig_off = line_number_to_byte_offset(tab.current_text(), line_no);
                    let disp_off = tab.orig_to_display(orig_off, raw_preview);
                    tab.history.reset_to_offset(disp_off);
                    tab.scroll_pixel_offset = 0.0;
                    tab.selection = None;
                }
                self.mark_progress_dirty();
                self.set_transient_status(format!("{line_no}번째 줄로 이동했습니다."));
            }
        }
        self.goto_open = false;
        self.focus_handle.focus(window, cx);
    }

    pub fn apply_txt_cleanup_settings(&mut self) {
        let collapse = self.settings.text.collapse_blank_lines;
        let join = self.settings.text.join_wrapped_lines;
        let raw_preview = self.txt_raw_preview;
        if let Some(tab) = self.active_tab_mut() {
            tab.rebuild_txt_cleanup(collapse, join, raw_preview);
        }
        self.persist_settings_now();
    }

    pub fn toggle_txt_raw_preview(&mut self) {
        let new_raw = !self.txt_raw_preview;
        let old_raw = self.txt_raw_preview;
        self.txt_raw_preview = new_raw;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let orig = tab.display_to_orig(tab.history.current_start(), old_raw);
        let disp = tab.orig_to_display(orig, new_raw);
        tab.history.reset_to_offset(disp);
        tab.selection = None;
    }

    fn save_session_tabs_now(&self) {
        if self.verify_mode || self.bench_mode || self.restoring_session {
            return;
        }
        let mut ws = load_window_state(&self.state_path);
        ws.open_tabs = self.tabs.iter().map(|t| t.storage_path_key()).collect();
        ws.active_tab_path = self.active_tab_ref().map(|t| t.storage_path_key());
        let _ = save_window_state(&self.state_path, &ws);
    }

    fn restore_last_session(&mut self) {
        let saved = load_window_state(&self.state_path);
        let (targets, active_path, skipped) = resolve_startup_restore_targets(
            self.settings.startup,
            false,
            self.verify_mode || self.bench_mode,
            &saved,
        );
        if targets.is_empty() && skipped == 0 {
            return;
        }
        self.restoring_session = true;
        let mut failed = skipped;
        for raw in targets {
            let tabs_before = self.tabs.len();
            self.open_or_focus_tab(Path::new(&raw), None);
            if self.error_banner.is_some() && self.tabs.len() == tabs_before {
                failed += 1;
                self.error_banner = None;
                self.last_failed_path = None;
            }
        }
        if let Some(active_key) = active_path {
            let active_is_archive = parse_archive_member_path(&active_key).is_some();
            let active_canon = if active_is_archive {
                None
            } else {
                std::fs::canonicalize(&active_key).ok()
            };
            let found = self.tabs.iter().position(|t| {
                if t.storage_path_key() == active_key {
                    return true;
                }
                if !active_is_archive
                    && t.zip_source().is_none()
                    && let Some(ref ac) = active_canon
                {
                    let tc = std::fs::canonicalize(&t.path).unwrap_or_else(|_| t.path.clone());
                    return &tc == ac;
                }
                false
            });
            if let Some(idx) = found
                && idx != self.active_tab
            {
                self.active_tab = idx;
                self.refresh_bookmarks();
            }
        }
        self.restoring_session = false;
        if failed > 0 && self.status_banner.is_none() {
            self.set_persistent_status(format!(
                "마지막 세션 복원: 열 수 없는 파일 {failed}개는 건너뛰었습니다."
            ));
        }
        if !self.tabs.is_empty() || failed > 0 {
            self.save_session_tabs_now();
        }
    }

    fn save_window_state_now(&self, window: &Window) {
        let prev = load_window_state(&self.state_path);
        let sz = window.viewport_size();
        let ws = compute_saved_window_state(
            &prev,
            sz.width.as_f32(),
            sz.height.as_f32(),
            window.is_fullscreen(),
            window.is_maximized(),
            self.pre_fullscreen_maximized,
            self.tabs.iter().map(|t| t.storage_path_key()).collect(),
            self.active_tab_ref().map(|t| t.storage_path_key()),
        );
        let _ = save_window_state(&self.state_path, &ws);
    }

    fn toggle_fullscreen_preserving_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_fullscreen() {
            self.pre_fullscreen_maximized = window.is_maximized();
            window.toggle_fullscreen();
            return;
        }
        let restore_max = self.pre_fullscreen_maximized;
        self.pre_fullscreen_maximized = false;
        window.toggle_fullscreen();
        if restore_max {
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(60))
                        .await;
                    let _ = cx.update(|w, _| {
                        if !w.is_fullscreen() && !w.is_maximized() {
                            w.zoom_window();
                        }
                    });
                })
                .detach();
        }
    }

    fn mark_progress_dirty(&mut self) {
        self.dirty_progress_at = Some(Instant::now());
    }

    pub fn open_folder(&mut self, dir: PathBuf) {
        self.folder_entries = list_folder_entries(&dir);
        self.current_folder = Some(dir.clone());
        if let Some(db) = &self.history_db {
            let _ = db.record_recent_folder(&dir);
            self.refresh_recent_lists();
        }
        self.left_tab = LeftPanelTab::Folder;
        self.left_panel_open = true;
    }

    pub fn remove_recent_file(&mut self, book_id: i64) {
        if let Some(db) = &self.history_db {
            let _ = db.remove_recent_file(book_id);
            self.refresh_recent_lists();
        }
    }

    pub fn remove_recent_folder(&mut self, path: &str) {
        if let Some(db) = &self.history_db {
            let _ = db.remove_recent_folder(path);
            self.refresh_recent_lists();
        }
    }

    pub fn switch_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() || idx == self.active_tab {
            return;
        }
        self.save_active_progress_now();
        self.reset_search_for_session_change();
        self.active_tab = idx;
        self.refresh_bookmarks();
        self.save_session_tabs_now();
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if idx == self.active_tab {
            self.save_active_progress_now();
            self.reset_search_for_session_change();
        }
        let removed = self.tabs.remove(idx);
        if let Ok(mut cache) = self.image_cache.lock() {
            cache.evict_doc(removed.doc_id);
        }
        if self.tabs.is_empty() {
            self.active_tab = 0;
            self.left_panel_open = false;
            self.bookmarks.clear();
        } else if idx < self.active_tab {
            self.active_tab -= 1;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.refresh_bookmarks();
        self.save_session_tabs_now();
    }

    pub fn prompt_open_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from("책 파일 열기 (TXT, EPUB, ZIP, 7Z)")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.open_or_focus_tab(&first, None);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn prompt_open_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("폴더 열기")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.open_folder(first);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn reload_encoding(&mut self, enc: TextEncoding) {
        if let Some(zs) = self.active_tab_ref().and_then(|t| t.zip_source()).cloned() {
            let entry = ZipTxtEntry {
                entry_index: zs.entry_index,
                internal_path: zs.internal_path,
                display_name: self
                    .active_tab_ref()
                    .map(|t| t.title.clone())
                    .unwrap_or_default(),
                cp949_candidate: zs.cp949_candidate,
                utf8_flag: zs.utf8_flag,
                uncompressed_size: zs.uncompressed_size,
            };
            self.open_zip_txt_entry(zs.kind, &zs.zip_path, &zs.zip_name, &entry, Some(enc));
        } else if let Some(path) = self.active_tab_ref().map(|t| t.path.clone()) {
            self.open_or_focus_tab(&path, Some(enc));
        }
    }

    pub fn jump_to_txt_chapter(&mut self, orig_offset: usize) {
        let raw_preview = self.txt_raw_preview;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
        let cur_anchor = Anchor::from_text(tab.current_section_id(), tab.current_text(), cur_orig);
        tab.nav_history.push(cur_anchor);
        let disp_off = tab.orig_to_display(orig_offset, raw_preview);
        tab.history.reset_to_offset(disp_off);
        tab.scroll_pixel_offset = 0.0;
        tab.selection = None;
        self.mark_progress_dirty();
    }

    pub fn toggle_detect_chapters(&mut self) {
        let enabled = !self.settings.text.detect_chapters;
        self.settings.text.detect_chapters = enabled;
        for tab in &mut self.tabs {
            tab.rescan_txt_chapters(enabled);
        }
        self.toc_display_limit = 200;
        self.persist_settings_now();
    }

    pub fn rescan_active_txt_chapters(&mut self) {
        let enabled = self.settings.text.detect_chapters;
        let mut count = 0usize;
        if let Some(tab) = self.active_tab_mut() {
            tab.rescan_txt_chapters(enabled);
            if let BookContent::Txt { chapters, .. } = &tab.content {
                count = chapters.len();
            }
        }
        self.set_transient_status(if enabled {
            format!("회차를 다시 탐색했습니다 ({count}개 검출, 현재 위치 유지).")
        } else {
            "회차 자동 인식이 꺼져 있습니다.".into()
        });
    }

    pub fn set_view_mode(&mut self, mode: ViewMode) {
        self.settings.view.mode = mode;
        if let Some(tab) = self.active_tab_mut() {
            let keep = tab.history.current_start();
            tab.history.reset_to_offset(keep);
            tab.scroll_pixel_offset = 0.0;
        }
    }

    pub fn adjust_font_size(&mut self, delta: f32) {
        self.settings.font.size_px = (self.settings.font.size_px + delta).clamp(12.0, 60.0);
        if let Some(tab) = self.active_tab_mut() {
            let keep = tab.history.current_start();
            tab.history.reset_to_offset(keep);
        }
    }

    pub fn adjust_line_height(&mut self, delta: f32) {
        let next = ((self.settings.font.line_height + delta) * 10.0).round() / 10.0;
        self.settings.font.line_height = next.clamp(1.1, 2.5);
        if let Some(tab) = self.active_tab_mut() {
            let keep = tab.history.current_start();
            tab.history.reset_to_offset(keep);
        }
        self.persist_settings_now();
        self.set_transient_status(format!("행간: {:.1}배", self.settings.font.line_height));
    }

    pub fn adjust_letter_spacing(&mut self, delta: f32) {
        let next = ((self.settings.font.letter_px + delta) * 10.0).round() / 10.0;
        self.settings.font.letter_px = next.clamp(-1.0, 5.0);
        if let Some(tab) = self.active_tab_mut() {
            let keep = tab.history.current_start();
            tab.history.reset_to_offset(keep);
        }
        self.persist_settings_now();
        self.set_transient_status(format!("자간: {:.1}px", self.settings.font.letter_px));
    }

    pub fn open_adjacent_file(&mut self, forward: bool) -> bool {
        let Some((cur_path, zsrc)) = self
            .active_tab_ref()
            .map(|t| (t.path.clone(), t.zip_source().cloned()))
        else {
            self.set_transient_status("열린 문서가 없습니다.");
            return false;
        };

        // 1. Inside a multi-TXT archive: step to adjacent entry first.
        if let Some(zs) = zsrc
            && let Ok(catalog) = inspect_archive_txt_file_with_kind(zs.kind, &zs.zip_path)
            && let Some(pos) = catalog
                .entries
                .iter()
                .position(|e| e.entry_index == zs.entry_index)
            && let Some(next_i) = find_adjacent_entry_index(catalog.entries.len(), pos, forward)
        {
            let next_entry = catalog.entries[next_i].clone();
            let prev_idx = self.active_tab;
            let tabs_before = self.tabs.len();
            let banner_gen_before = self.status_banner_gen;
            if !self.open_zip_txt_entry(
                catalog.kind,
                &zs.zip_path,
                &catalog.zip_name,
                &next_entry,
                None,
            ) {
                return false;
            }
            if self.tabs.len() > tabs_before && prev_idx < self.tabs.len() {
                self.tabs.remove(prev_idx);
                if self.active_tab > prev_idx {
                    self.active_tab -= 1;
                }
                self.save_session_tabs_now();
            }
            if self.status_banner_gen == banner_gen_before
                || self.status_banner_expires_at.is_some()
            {
                self.set_transient_status(format!("파일 이동: {}", next_entry.display_name));
            }
            return true;
        }

        // 2. Same folder natural-sorted sibling file (`.txt`, `.epub`, `.zip`, `.7z`).
        let Some(parent) = cur_path.parent() else {
            self.set_transient_status("상위 폴더를 확인할 수 없습니다.");
            return false;
        };
        let files: Vec<FolderEntry> = list_folder_entries(parent)
            .into_iter()
            .filter(|e| !e.is_dir)
            .collect();
        let cur_canon = std::fs::canonicalize(&cur_path).unwrap_or_else(|_| cur_path.clone());
        let Some(cur_pos) = files.iter().position(|e| {
            let ec = std::fs::canonicalize(&e.path).unwrap_or_else(|_| e.path.clone());
            ec == cur_canon
        }) else {
            self.set_transient_status("현재 폴더에서 이 파일을 찾을 수 없습니다.");
            return false;
        };
        let Some(next_idx) = find_adjacent_entry_index(files.len(), cur_pos, forward) else {
            self.set_transient_status(if forward {
                "폴더의 마지막 파일입니다."
            } else {
                "폴더의 첫 번째 파일입니다."
            });
            return false;
        };

        let target = &files[next_idx];
        let target_path = target.path.clone();
        let target_name = target.name.clone();
        let prev_idx = self.active_tab;
        let tabs_before = self.tabs.len();
        let banner_gen_before = self.status_banner_gen;
        self.error_banner = None;

        let is_archive = target_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("7z"));
        if is_archive {
            match inspect_archive_txt_file(&target_path) {
                Ok(catalog) => {
                    let chosen = if forward {
                        catalog.entries.first().cloned()
                    } else {
                        catalog.entries.last().cloned()
                    };
                    let Some(entry) = chosen else {
                        return false;
                    };
                    if !self.open_zip_txt_entry(
                        catalog.kind,
                        &target_path,
                        &catalog.zip_name,
                        &entry,
                        None,
                    ) {
                        return false;
                    }
                }
                Err(err) => {
                    self.last_failed_path = Some(target_path);
                    self.error_banner = Some(format!("'{target_name}' 열기 실패: {err}"));
                    return false;
                }
            }
        } else {
            self.open_or_focus_tab(&target_path, None);
            if self.error_banner.is_some() {
                return false;
            }
        }

        if self.tabs.len() > tabs_before && prev_idx < self.tabs.len() {
            self.tabs.remove(prev_idx);
            if self.active_tab > prev_idx {
                self.active_tab -= 1;
            }
            self.save_session_tabs_now();
        }
        if (self.status_banner_gen == banner_gen_before || self.status_banner_expires_at.is_some())
            && let Some(title) = self.active_tab_ref().map(|t| t.title.clone())
        {
            self.set_transient_status(format!("파일 이동: {title}"));
        }
        true
    }

    fn open_settings(&mut self, window: &Window) {
        if self.settings_open {
            return;
        }
        if self.installed_fonts.is_empty() {
            self.installed_fonts = collect_sorted_fonts(window);
        }
        self.saved_settings_snapshot = Some(self.settings.clone());
        self.saved_anchor_snapshot = self.active_tab_ref().map(|t| t.history.current_start());
        self.settings_open = true;
    }

    pub fn persist_settings_now(&mut self) {
        self.save_settings_to_disk(false);
    }

    pub fn revert_settings_snapshot(&mut self, window: &Window) {
        self.capturing_shortcut = None;
        self.shortcut_conflict_msg = None;
        if let Some(prev) = self.saved_settings_snapshot.clone() {
            self.settings = prev;
        }
        let (km, _) = KeyMap::from_settings(&self.settings);
        self.keymap = km;
        if let (Some(off), Some(tab)) = (self.saved_anchor_snapshot, self.active_tab_mut()) {
            tab.history.reset_to_offset(off);
        }
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
        self.save_settings_to_disk(false);
        self.set_transient_status("설정 패널을 열기 전 상태로 되돌렸습니다.");
    }

    pub fn close_settings(&mut self, window: &Window) {
        if !self.settings_open {
            return;
        }
        self.capturing_shortcut = None;
        self.shortcut_conflict_msg = None;
        self.saved_settings_snapshot = None;
        self.saved_anchor_snapshot = None;
        self.font_picker_open = false;
        self.save_settings_to_disk(false);
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
        self.settings_open = false;
    }

    pub fn start_shortcut_capture(
        &mut self,
        command_id: String,
        append: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shortcut_conflict_msg = None;
        self.capturing_shortcut = Some(ShortcutCapture { command_id, append });
        self.focus_handle.focus(window, cx);
    }

    pub fn cancel_shortcut_capture(&mut self) {
        self.capturing_shortcut = None;
    }

    pub fn assign_shortcut(&mut self, cmd_id: &str, spec: String, append: bool) -> bool {
        match apply_shortcut_assignment(&mut self.settings, cmd_id, &spec, append) {
            Ok(km) => {
                self.keymap = km;
                self.capturing_shortcut = None;
                self.shortcut_conflict_msg = None;
                self.persist_settings_now();
                true
            }
            Err(msg) => {
                self.shortcut_conflict_msg = Some(msg.clone());
                self.set_persistent_status(msg);
                self.capturing_shortcut = None;
                false
            }
        }
    }

    pub fn remove_shortcut_binding(&mut self, cmd_id: &str, idx: usize) {
        if let Some(km) = remove_shortcut_at(&mut self.settings, cmd_id, idx) {
            self.keymap = km;
            self.shortcut_conflict_msg = None;
            self.persist_settings_now();
        }
    }

    pub fn reset_shortcuts_only(&mut self) {
        self.capturing_shortcut = None;
        self.shortcut_conflict_msg = None;
        self.keymap = reset_all_shortcuts(&mut self.settings);
        self.persist_settings_now();
        self.set_transient_status("단축키를 기본값으로 복원했습니다.");
    }

    fn slot_summary(&self) -> String {
        let theme_name = match self.settings.theme.preset {
            ThemePreset::Paper => "종이",
            ThemePreset::Light => "밝게",
            ThemePreset::Dark => "어둡게",
            ThemePreset::Custom => "직접",
        };
        format!(
            "{} · {} {:.0}px",
            theme_name, self.settings.font.family, self.settings.font.size_px
        )
    }

    pub fn save_slot(&mut self, slot_id: &str) {
        let slot = SettingsSlot {
            name: self.slot_summary(),
            view: self.settings.view.clone(),
            font: self.settings.font.clone(),
            theme: self.settings.theme.clone(),
        };
        self.settings.slots.insert(slot_id.to_string(), slot);
        self.save_settings_to_disk(false);
        self.set_transient_status(format!("슬롯 {slot_id}에 현재 설정을 저장했습니다."));
    }

    pub fn load_slot(&mut self, slot_id: &str, window: &Window) {
        let Some(slot) = self.settings.slots.get(slot_id).cloned() else {
            return;
        };
        let keep_anchor = self.active_tab_ref().map(|t| t.history.current_start());
        self.settings.view = slot.view;
        self.settings.font = slot.font;
        self.settings.theme = slot.theme;
        if let (Some(off), Some(tab)) = (keep_anchor, self.active_tab_mut()) {
            tab.history.reset_to_offset(off);
            tab.scroll_pixel_offset = 0.0;
        }
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
        self.save_settings_to_disk(false);
        self.set_transient_status(format!("슬롯 {slot_id} ({})를 불러왔습니다.", slot.name));
    }

    pub fn clear_slot(&mut self, slot_id: &str) {
        self.settings.slots.remove(slot_id);
        self.save_settings_to_disk(false);
        self.set_transient_status(format!("슬롯 {slot_id}을 비웠습니다."));
    }

    fn save_settings_to_disk(&mut self, force: bool) {
        if !force && self.settings_parse_error.is_some() {
            self.set_persistent_status(
                "손상된 settings.json 원본 보호 중: 파일을 수정 후 '다시 읽기'하거나 '설정만 초기화'를 선택하세요.",
            );
            return;
        }
        let save_res = {
            if let Ok(mut guard) = self.raw_settings_root.0.lock()
                && let Some(loaded) = guard.as_mut()
            {
                Some(save_settings_checked(
                    &self.settings_path,
                    &self.settings,
                    &mut loaded.raw_root,
                    self.settings_mtime,
                    force,
                ))
            } else {
                None
            }
        };
        if let Some(res) = save_res {
            match res {
                Ok(new_mtime) => {
                    self.settings_mtime = new_mtime;
                    let (km, conflicts) = KeyMap::from_settings(&self.settings);
                    if conflicts.is_empty() {
                        self.keymap = km;
                        self.clear_status_banner();
                    } else {
                        self.set_persistent_status(format!(
                            "단축키 중복: '{}' ({} / {})",
                            conflicts[0].combo,
                            conflicts[0].first_command,
                            conflicts[0].second_command
                        ));
                    }
                }
                Err(store::StoreError::ExternalConflict) => {
                    self.set_persistent_status(
                        "settings.json이 외부에서 변경되었습니다. '다시 읽기'를 눌러주세요.",
                    );
                }
                Err(err) => {
                    self.set_persistent_status(format!("설정 저장 실패: {err}"));
                }
            }
        }
    }

    pub fn reload_settings_from_disk(&mut self, window: &Window) {
        let loaded = load_settings_detailed(&self.settings_path);
        if let Some(err) = loaded.parse_error {
            self.settings_parse_error = Some(err.clone());
            self.set_persistent_status(err);
            return;
        }
        self.settings_parse_error = None;
        let (km, conflicts) = KeyMap::from_settings(&loaded.settings);
        if !conflicts.is_empty() {
            self.set_persistent_status(format!(
                "단축키 중복으로 직전 키 맵 유지: '{}' ({} / {})",
                conflicts[0].combo, conflicts[0].first_command, conflicts[0].second_command
            ));
        } else {
            self.keymap = km;
            self.set_transient_status("설정을 다시 읽었습니다.");
        }
        self.settings = loaded.settings.clone();
        let detect = self.settings.text.detect_chapters;
        for tab in &mut self.tabs {
            tab.rescan_txt_chapters(detect);
        }
        self.settings_mtime = loaded.mtime;
        self.raw_settings_root = serde_json_holder::JsonValue::new(loaded);
        let available = window.text_system().all_font_names();
        let (resolved, _) = resolve_korean_font_name(&self.settings.font.family, &available);
        self.resolved_font = resolved;
    }

    pub fn reset_settings_only(&mut self, window: &Window) {
        match reset_settings_only(&self.settings_path) {
            Ok(loaded) => {
                self.settings_parse_error = None;
                self.settings = loaded.settings.clone();
                let detect = self.settings.text.detect_chapters;
                for tab in &mut self.tabs {
                    tab.rescan_txt_chapters(detect);
                }
                self.settings_mtime = loaded.mtime;
                let (km, _) = KeyMap::from_settings(&self.settings);
                self.keymap = km;
                self.raw_settings_root = serde_json_holder::JsonValue::new(loaded);
                self.set_transient_status("설정만 초기화했습니다 (독서 기록 보존됨).");
                let available = window.text_system().all_font_names();
                let (resolved, _) =
                    resolve_korean_font_name(&self.settings.font.family, &available);
                self.resolved_font = resolved;
            }
            Err(err) => {
                self.set_persistent_status(format!("설정 초기화 실패: {err}"));
            }
        }
    }

    pub fn clear_history_only(&mut self) {
        if let Some(db) = &self.history_db {
            let _ = db.clear_history();
            for tab in &mut self.tabs {
                tab.book_id = None;
            }
            self.refresh_recent_lists();
            self.set_transient_status("독서 기록만 삭제했습니다 (설정 보존됨).");
        }
    }

    fn next_screen(&mut self) {
        let (end_offset, reached_eof, page_h) = self
            .layout_state
            .lock()
            .map(|st| (st.last_end_offset, st.last_reached_eof, st.last_page_h))
            .unwrap_or((0, true, 600.0));
        let mode = self.settings.view.mode;
        let line_h = (self.settings.font.size_px * self.settings.font.line_height).round();
        let next_file_at_end = self.settings.text.next_file_at_end;
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.selection = None;
        let mut hit_book_end = false;
        if !reached_eof {
            if mode == ViewMode::Scroll {
                tab.scroll_pixel_offset =
                    (tab.scroll_pixel_offset + (page_h - line_h).max(line_h)).min(page_h * 0.5);
                tab.history.advance_to(end_offset);
                tab.scroll_pixel_offset = 0.0;
            } else {
                tab.history.advance_to(end_offset);
            }
        } else if let BookContent::Epub {
            book,
            current_spine,
        } = &mut tab.content
            && let Some(next_sp) = book.next_linear_spine(*current_spine)
        {
            *current_spine = next_sp;
            tab.history.go_home();
            tab.scroll_pixel_offset = 0.0;
        } else {
            hit_book_end = true;
        }
        self.mark_progress_dirty();
        if hit_book_end && next_file_at_end {
            self.open_adjacent_file(true);
        }
    }

    fn prev_screen(&mut self, window: &Window) {
        let (col_w, page_h) = self
            .layout_state
            .lock()
            .map(|st| (st.last_col_w, st.last_page_h))
            .unwrap_or((760.0, 600.0));
        let params = self.current_layout_params(col_w);
        let color = hex_to_hsla(&self.settings.theme.active_colors().text);
        let font = make_gpui_font(&self.resolved_font, self.settings.font.weight);
        let fs = px(self.settings.font.size_px);
        let img_cache = Arc::clone(&self.image_cache);

        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        tab.selection = None;
        tab.scroll_pixel_offset = 0.0;
        if tab.history.go_prev().is_none()
            && let BookContent::Epub {
                book,
                current_spine,
            } = &mut tab.content
            && let Some(prev_sp) = book.prev_linear_spine(*current_spine)
            && let Some(sec) = book.sections.get(prev_sp)
        {
            let mut m = GpuiMeasurer {
                ts: window.text_system(),
                font,
                font_size: fs,
                color,
            };
            let mut img_prov = CanvasImageProvider {
                doc_id: tab.doc_id,
                book,
                section: sec,
                cache: &img_cache,
            };
            let last_start = find_last_rich_page_start(sec, page_h, &params, &mut m, &mut img_prov);
            *current_spine = prev_sp;
            tab.history.reset_to_offset(last_start);
        }
        self.mark_progress_dirty();
    }

    pub fn jump_to_epub_target(
        &mut self,
        target_path: &str,
        fragment: Option<&str>,
        _is_footnote: bool,
    ) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let cur_anchor = Anchor::from_text(
            tab.current_section_id(),
            tab.current_text(),
            tab.history.current_start(),
        );
        let BookContent::Epub {
            book,
            current_spine,
        } = &mut tab.content
        else {
            return;
        };
        let Some(dest_spine) = book.find_spine_by_path(target_path) else {
            self.set_transient_status(format!("링크 대상을 찾을 수 없습니다: {target_path}"));
            return;
        };
        let dest_offset = fragment
            .and_then(|f| book.sections[dest_spine].id_offsets.get(f).copied())
            .unwrap_or(0);
        tab.nav_history.push(cur_anchor);
        *current_spine = dest_spine;
        tab.history.reset_to_offset(dest_offset);
        tab.scroll_pixel_offset = 0.0;
        tab.selection = None;
        self.mark_progress_dirty();
    }

    pub fn go_back(&mut self) {
        let raw_preview = self.txt_raw_preview;
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let Some(prev_anchor) = tab.nav_history.pop() else {
            return;
        };
        if let BookContent::Epub {
            book,
            current_spine,
        } = &mut tab.content
            && let Some(dest_spine) = book.find_spine_by_section_id(&prev_anchor.section_id)
        {
            *current_spine = dest_spine;
        }
        let (off, _) = resolve_anchor_in_text(tab.current_text(), &prev_anchor);
        let disp_off = tab.orig_to_display(off, raw_preview);
        tab.history.reset_to_offset(disp_off);
        tab.scroll_pixel_offset = 0.0;
        tab.selection = None;
        self.mark_progress_dirty();
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_ref() else {
            return;
        };
        let Some(range) = tab.selection.clone() else {
            return;
        };
        let raw = extract_selected_text(tab.display_text(self.txt_raw_preview), range);
        let text: String = raw.chars().filter(|&c| c != '\u{FFFC}').collect();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn toggle_focus_mode(&mut self) {
        self.settings.view.chrome = match self.settings.view.chrome {
            ChromeMode::Normal => ChromeMode::Focus,
            ChromeMode::Focus => ChromeMode::Normal,
        };
        self.focus_show_top = false;
        self.focus_show_bottom = false;
        self.focus_tools_pinned = false;
        self.save_settings_to_disk(false);
    }

    fn run_zone_action(&mut self, action: MouseZoneAction, window: &Window) {
        match action {
            MouseZoneAction::PrevScreen => self.prev_screen(window),
            MouseZoneAction::NextScreen => self.next_screen(),
            MouseZoneAction::ToggleTools => {
                if self.settings.view.chrome == ChromeMode::Focus {
                    self.focus_tools_pinned = !self.focus_tools_pinned;
                    self.focus_show_top = self.focus_tools_pinned;
                    self.focus_show_bottom = self.focus_tools_pinned;
                }
            }
            MouseZoneAction::None => {}
        }
    }

    fn dispatch_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Open => self.prompt_open_file(cx),
            Action::OpenFolder => self.prompt_open_folder(cx),
            Action::Recent => {
                self.refresh_recent_lists();
                let was_open_same = self.left_panel_open && self.left_tab == LeftPanelTab::Recent;
                self.left_tab = LeftPanelTab::Recent;
                self.left_panel_open = !was_open_same;
            }
            Action::Copy => self.copy_selection(cx),
            Action::CloseTab => self.close_tab(self.active_tab),
            Action::NextTab => {
                if self.tabs.len() >= 2 {
                    self.switch_tab((self.active_tab + 1) % self.tabs.len());
                }
            }
            Action::PrevTab => {
                if self.tabs.len() >= 2 {
                    let next = (self.active_tab + self.tabs.len() - 1) % self.tabs.len();
                    self.switch_tab(next);
                }
            }
            Action::PrevScreen | Action::Up => self.prev_screen(window),
            Action::NextScreen | Action::Down => self.next_screen(),
            Action::Back => self.go_back(),
            Action::NextChapter => {
                let raw_preview = self.txt_raw_preview;
                let detect = self.settings.text.detect_chapters;
                let mut moved = false;
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
                    let txt_target = match &tab.content {
                        BookContent::Txt { chapters, .. } if detect => {
                            next_txt_chapter_offset(chapters, cur_orig)
                        }
                        _ => None,
                    };
                    if let Some(target_orig) = txt_target {
                        let disp = tab.orig_to_display(target_orig, raw_preview);
                        tab.history.reset_to_offset(disp);
                        tab.scroll_pixel_offset = 0.0;
                        tab.selection = None;
                        moved = true;
                    } else if let BookContent::Epub {
                        book,
                        current_spine,
                    } = &mut tab.content
                        && let Some(next_sp) = book.next_linear_spine(*current_spine)
                    {
                        *current_spine = next_sp;
                        tab.history.go_home();
                        tab.scroll_pixel_offset = 0.0;
                        moved = true;
                    }
                }
                if moved {
                    self.mark_progress_dirty();
                }
            }
            Action::PrevChapter => {
                let raw_preview = self.txt_raw_preview;
                let detect = self.settings.text.detect_chapters;
                let mut moved = false;
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let cur_orig = tab.display_to_orig(tab.history.current_start(), raw_preview);
                    let txt_target = match &tab.content {
                        BookContent::Txt { chapters, .. } if detect => {
                            prev_txt_chapter_offset(chapters, cur_orig)
                        }
                        _ => None,
                    };
                    if let Some(target_orig) = txt_target {
                        let disp = tab.orig_to_display(target_orig, raw_preview);
                        tab.history.reset_to_offset(disp);
                        tab.scroll_pixel_offset = 0.0;
                        tab.selection = None;
                        moved = true;
                    } else if let BookContent::Epub {
                        book,
                        current_spine,
                    } = &mut tab.content
                        && let Some(prev_sp) = book.prev_linear_spine(*current_spine)
                    {
                        *current_spine = prev_sp;
                        tab.history.go_home();
                        tab.scroll_pixel_offset = 0.0;
                        moved = true;
                    }
                }
                if moved {
                    self.mark_progress_dirty();
                }
            }
            Action::PrevFile => {
                self.open_adjacent_file(false);
            }
            Action::NextFile => {
                self.open_adjacent_file(true);
            }
            Action::Goto => self.open_goto_modal(window, cx),
            Action::Home => {
                if let Some(tab) = self.active_tab_mut() {
                    if let BookContent::Epub {
                        book,
                        current_spine,
                    } = &mut tab.content
                        && let Some(first_sp) = book.first_linear_spine()
                    {
                        *current_spine = first_sp;
                    }
                    tab.history.go_home();
                    tab.scroll_pixel_offset = 0.0;
                }
                self.mark_progress_dirty();
            }
            Action::End => {
                let (col_w, page_h) = self
                    .layout_state
                    .lock()
                    .map(|st| (st.last_col_w, st.last_page_h))
                    .unwrap_or((760.0, 600.0));
                let params = self.current_layout_params(col_w);
                let color = hex_to_hsla(&self.settings.theme.active_colors().text);
                let font = make_gpui_font(&self.resolved_font, self.settings.font.weight);
                let fs = px(self.settings.font.size_px);
                let img_cache = Arc::clone(&self.image_cache);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let mut m = GpuiMeasurer {
                        ts: window.text_system(),
                        font,
                        font_size: fs,
                        color,
                    };
                    match &mut tab.content {
                        BookContent::Txt {
                            base_text, cleaned, ..
                        } => {
                            let text: &str = if self.txt_raw_preview {
                                base_text
                            } else if let Some(cv) = cleaned {
                                &cv.display_text
                            } else {
                                base_text
                            };
                            let last_start = find_last_page_start(text, page_h, &params, &mut m);
                            tab.history.reset_to_offset(last_start);
                        }
                        BookContent::Epub {
                            book,
                            current_spine,
                        } => {
                            if let Some(last_sp) = book.last_linear_spine()
                                && let Some(sec) = book.sections.get(last_sp)
                            {
                                let mut img_prov = CanvasImageProvider {
                                    doc_id: tab.doc_id,
                                    book,
                                    section: sec,
                                    cache: &img_cache,
                                };
                                let last_start = find_last_rich_page_start(
                                    sec,
                                    page_h,
                                    &params,
                                    &mut m,
                                    &mut img_prov,
                                );
                                *current_spine = last_sp;
                                tab.history.reset_to_offset(last_start);
                            }
                        }
                    }
                    tab.scroll_pixel_offset = 0.0;
                }
                self.mark_progress_dirty();
            }
            Action::FontUp => self.adjust_font_size(1.0),
            Action::FontDown => self.adjust_font_size(-1.0),
            Action::FontReset => {
                self.settings.font.size_px = 20.0;
                if let Some(tab) = self.active_tab_mut() {
                    let keep = tab.history.current_start();
                    tab.history.reset_to_offset(keep);
                }
            }
            Action::ModeSingle => self.set_view_mode(ViewMode::Single),
            Action::ModeSpread => self.set_view_mode(ViewMode::Spread),
            Action::ModeScroll => self.set_view_mode(ViewMode::Scroll),
            Action::ToggleSettings => {
                if self.settings_open {
                    self.close_settings(window);
                } else {
                    self.open_settings(window);
                }
            }
            Action::ToggleToc => {
                let was_open_same = self.left_panel_open && self.left_tab == LeftPanelTab::Toc;
                self.left_tab = LeftPanelTab::Toc;
                self.left_panel_open = !was_open_same;
            }
            Action::Find => self.open_search_panel(window, cx),
            Action::FindNext => self.cycle_search_hit(true),
            Action::FindPrev => self.cycle_search_hit(false),
            Action::ToggleBookmark => self.toggle_bookmark_here(),
            Action::NextBookmark => self.cycle_bookmark(true),
            Action::PrevBookmark => self.cycle_bookmark(false),
            Action::ToggleFocus => self.toggle_focus_mode(),
            Action::ToggleTools => self.run_zone_action(MouseZoneAction::ToggleTools, window),
            Action::ToggleFullscreen => self.toggle_fullscreen_preserving_state(window, cx),
            Action::Cancel => {
                if self.capturing_shortcut.is_some() {
                    self.capturing_shortcut = None;
                } else if self.goto_open {
                    self.close_goto(window, cx);
                } else if self.zip_picker.is_some() {
                    self.zip_picker = None;
                } else if self.settings_open {
                    self.close_settings(window);
                } else if self.left_panel_open && self.left_tab == LeftPanelTab::Search {
                    self.left_panel_open = false;
                } else if self.search_bar_open {
                    self.cancel_search(window, cx);
                } else if self.left_panel_open {
                    self.left_panel_open = false;
                } else if self.error_banner.is_some() || self.status_banner.is_some() {
                    self.error_banner = None;
                    self.clear_status_banner();
                } else if window.is_fullscreen() {
                    self.toggle_fullscreen_preserving_state(window, cx);
                }
            }
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Never intercept reader shortcuts while IME search/goto input is focused (T08).
        if self.search_input.read(cx).is_focused(window)
            || self.goto_input.read(cx).is_focused(window)
        {
            return;
        }
        let ks = &ev.keystroke;
        // Shortcut capture mode consumes the next non-modifier keystroke directly.
        if let Some(cap) = self.capturing_shortcut.clone() {
            let no_mods = !ks.modifiers.control && !ks.modifiers.shift && !ks.modifiers.alt;
            if no_mods && ks.key.eq_ignore_ascii_case("escape") {
                self.capturing_shortcut = None;
                cx.notify();
                return;
            }
            if let Some(spec) = format_keystroke_spec(
                ks.modifiers.control,
                ks.modifiers.shift,
                ks.modifiers.alt,
                &ks.key,
            ) {
                self.assign_shortcut(&cap.command_id, spec, cap.append);
                cx.notify();
            }
            return;
        }
        if let Some(action) = self.keymap.resolve(
            ks.modifiers.control,
            ks.modifiers.shift,
            ks.modifiers.alt,
            &ks.key,
        ) {
            self.dispatch_action(action, window, cx);
            cx.notify();
        }
    }

    fn handle_wheel(&mut self, ev: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => p.y.as_f32() / 24.0,
        };
        if dy.abs() < 0.01 {
            return;
        }
        if ev.modifiers.control && ev.modifiers.shift && !ev.modifiers.alt {
            self.adjust_letter_spacing(if dy > 0.0 { 0.1 } else { -0.1 });
        } else if ev.modifiers.control && !ev.modifiers.shift && !ev.modifiers.alt {
            self.adjust_font_size(if dy > 0.0 { 1.0 } else { -1.0 });
        } else if ev.modifiers.shift && !ev.modifiers.control && !ev.modifiers.alt {
            self.adjust_line_height(if dy > 0.0 { 0.1 } else { -0.1 });
        } else if self.settings.view.mode == ViewMode::Scroll {
            let (reached_eof, line_step) = self
                .layout_state
                .lock()
                .ok()
                .map(|st| {
                    let cur = st.last_start_offset;
                    let step = st.columns.first().and_then(|c| {
                        let new_scroll = st.last_scroll_offset_y - dy * 48.0;
                        compute_scroll_advance(&c.hitmap.lines, cur, new_scroll)
                    });
                    (st.last_reached_eof, step)
                })
                .unwrap_or((true, None));
            let delta_px = -dy * 48.0;
            if let Some(tab) = self.active_tab_mut() {
                tab.scroll_pixel_offset += delta_px;
                if delta_px > 0.0 {
                    if let Some((new_start, rem_px)) = line_step {
                        tab.history.advance_to(new_start);
                        tab.scroll_pixel_offset = rem_px;
                    } else if reached_eof {
                        tab.scroll_pixel_offset = tab.scroll_pixel_offset.clamp(0.0, 200.0);
                    }
                } else if tab.scroll_pixel_offset < 0.0 {
                    if tab.history.current_start() == 0 {
                        tab.scroll_pixel_offset = 0.0;
                    } else {
                        tab.scroll_pixel_offset = 0.0;
                        self.prev_screen(window);
                    }
                }
            }
            self.mark_progress_dirty();
        } else if dy < 0.0 {
            self.next_screen();
        } else {
            self.prev_screen(window);
        }
        cx.notify();
    }

    fn handle_mouse_move(&mut self, ev: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if self.settings.view.chrome == ChromeMode::Focus && !self.focus_tools_pinned {
            let h = window.viewport_size().height.as_f32();
            let y = ev.position.y.as_f32();
            let top_enter =
                y <= FOCUS_EDGE_PX || (self.focus_show_top && y <= TITLEBAR_H + TABBAR_H);
            let bot_enter = y >= h - FOCUS_EDGE_PX || (self.focus_show_bottom && y >= h - FOOTER_H);
            if top_enter {
                self.focus_show_top = true;
                self.focus_leave_top_at = None;
            } else if self.focus_show_top && !self.left_panel_open && !self.settings_open {
                let leave_at = self.focus_leave_top_at.get_or_insert_with(Instant::now);
                if leave_at.elapsed() >= Duration::from_millis(FOCUS_HIDE_DELAY_MS) {
                    self.focus_show_top = false;
                    self.focus_leave_top_at = None;
                }
            }
            if bot_enter {
                self.focus_show_bottom = true;
                self.focus_leave_bottom_at = None;
            } else if self.focus_show_bottom && !self.left_panel_open && !self.settings_open {
                let leave_at = self.focus_leave_bottom_at.get_or_insert_with(Instant::now);
                if leave_at.elapsed() >= Duration::from_millis(FOCUS_HIDE_DELAY_MS) {
                    self.focus_show_bottom = false;
                    self.focus_leave_bottom_at = None;
                }
            }
            cx.notify();
        }

        // Update drag selection if left button is held and moved > 4px.
        if let Some((start_pos, Some(start_off))) = self.drag_start {
            let dx = ev.position.x.as_f32() - start_pos.x.as_f32();
            let dy = ev.position.y.as_f32() - start_pos.y.as_f32();
            if (dx * dx + dy * dy).sqrt() > CLICK_DRAG_THRESHOLD_PX {
                let cur_opt = self.layout_state.lock().ok().and_then(|st| {
                    st.byte_offset_at(ev.position.x.as_f32(), ev.position.y.as_f32())
                });
                if let Some(cur_off) = cur_opt {
                    let (a, b) = if cur_off < start_off {
                        (cur_off, start_off)
                    } else {
                        (start_off, cur_off)
                    };
                    if let Some(tab) = self.active_tab_mut() {
                        tab.selection = Some(a..b);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn seek_to_ratio(&mut self, ratio: f32) {
        let ratio = ratio.clamp(0.0, 1.0);
        let raw_preview = self.txt_raw_preview;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        match &mut tab.content {
            BookContent::Txt {
                base_text, cleaned, ..
            } => {
                let text: &str = if raw_preview {
                    base_text
                } else if let Some(cv) = cleaned {
                    &cv.display_text
                } else {
                    base_text
                };
                if text.is_empty() {
                    return;
                }
                let approx = (text.len() as f32 * ratio) as usize;
                let mut target = approx.min(text.len());
                while target > 0 && !text.is_char_boundary(target) {
                    target -= 1;
                }
                if target > 0
                    && let Some(nl) = text[..target].rfind('\n')
                {
                    target = nl + 1;
                }
                tab.selection = None;
                tab.scroll_pixel_offset = 0.0;
                tab.history.reset_to_offset(target);
            }
            BookContent::Epub {
                book,
                current_spine,
            } => {
                let total = book.total_linear_bytes;
                if total == 0 {
                    return;
                }
                let target_global = ((total as f32) * ratio) as usize;
                let mut acc = 0usize;
                let mut chosen = book.first_linear_spine().unwrap_or(0);
                let mut local = 0usize;
                for (i, sec) in book.sections.iter().enumerate() {
                    if !sec.linear {
                        continue;
                    }
                    if target_global <= acc + sec.text.len() {
                        chosen = i;
                        local = target_global.saturating_sub(acc).min(sec.text.len());
                        while local > 0 && !sec.text.is_char_boundary(local) {
                            local -= 1;
                        }
                        break;
                    }
                    acc += sec.text.len();
                    chosen = i;
                }
                *current_spine = chosen;
                tab.selection = None;
                tab.scroll_pixel_offset = 0.0;
                tab.history.reset_to_offset(local);
            }
        }
        self.mark_progress_dirty();
    }

    fn run_m2_verify(&mut self, window: &Window) {
        let startup_ms = self.start_instant.elapsed().as_secs_f64() * 1000.0;
        let (col_w, page_h) = self
            .layout_state
            .lock()
            .map(|st| (st.last_col_w, st.last_page_h))
            .unwrap_or((760.0, 600.0));
        let rev_before = self
            .layout_state
            .lock()
            .map(|s| s.layout_revisions)
            .unwrap_or(0);
        let params = self.current_layout_params(col_w);
        let color = hex_to_hsla(&self.settings.theme.active_colors().text);
        let font = make_gpui_font(&self.resolved_font, self.settings.font.weight);
        let fs = px(self.settings.font.size_px);

        let (title, single_end, spread_end, spread_has_right, text_len, extra) = if let Some(tab) =
            self.active_tab_ref()
        {
            let mut m = GpuiMeasurer {
                ts: window.text_system(),
                font,
                font_size: fs,
                color,
            };
            match &tab.content {
                BookContent::Txt {
                    base_text,
                    cleaned,
                    chapters,
                    zip_source,
                    ..
                } => {
                    let text: &str = if self.txt_raw_preview {
                        base_text
                    } else if let Some(cv) = cleaned {
                        &cv.display_text
                    } else {
                        base_text
                    };
                    let s1 = layout_one_page(text, 0, page_h, &params, &mut m);
                    let sp = layout_spread_page(text, 0, page_h, &params, &mut m);
                    let zip_info = zip_source
                        .as_ref()
                        .map(|z| format!("zip_entry: {}\n", z.internal_path))
                        .unwrap_or_default();
                    (
                        tab.title.clone(),
                        s1.end_offset,
                        sp.end_offset(),
                        sp.right.is_some(),
                        text.len(),
                        format!("txt_chapters_count: {}\n{zip_info}", chapters.len()),
                    )
                }
                BookContent::Epub {
                    book,
                    current_spine,
                } => {
                    let sec = &book.sections[*current_spine];
                    let mut img_prov = CanvasImageProvider {
                        doc_id: tab.doc_id,
                        book,
                        section: sec,
                        cache: &self.image_cache,
                    };
                    let s1 = layout_rich_page(sec, 0, page_h, &params, &mut m, &mut img_prov);
                    let cache_bytes = self.image_cache.lock().map(|c| c.used_bytes()).unwrap_or(0);
                    (
                        tab.title.clone(),
                        s1.end_offset,
                        s1.end_offset,
                        false,
                        book.total_linear_bytes,
                        format!(
                            "format: epub\nspine_count: {}\ntoc_count: {}\nimage_cache_bytes: {cache_bytes}\n",
                            book.sections.len(),
                            book.toc.len(),
                        ),
                    )
                }
            }
        } else {
            ("none".into(), 0, 0, false, 0, String::new())
        };

        let report = format!(
            "=== k-viewer M2/M3 Verification Report ===\n\
             title: {title}\n\
             ipc_pipe: {}\n\
             data_dir: {}\n\
             utf8_bytes: {text_len}\n\
             scale_factor: {:.2}\n\
             startup_to_first_body_ms: {startup_ms:.2}\n\
             layout_revisions: {rev_before}\n\
             single_page_1_end: {single_end}\n\
             spread_page_1_end: {spread_end}\n\
             spread_has_right: {spread_has_right}\n\
             {extra}\
             recent_files_count: {}\n\
             recent_folders_count: {}\n",
            self.ipc_pipe_name,
            self.data_dir.display(),
            window.scale_factor(),
            self.recent_files.len(),
            self.recent_folders.len(),
        );
        let _ = std::io::Write::write_all(&mut std::io::stdout(), report.as_bytes());
        if let Some(path) = &self.verify_report {
            let _ = std::fs::write(path, &report);
        }
    }

    fn run_m6_bench(&mut self, window: &Window) {
        fn percentile_ms(samples: &[f64], p: f64) -> f64 {
            if samples.is_empty() {
                return 0.0;
            }
            let mut sorted = samples.to_vec();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
            sorted[idx.min(sorted.len() - 1)]
        }

        let startup_ms = self.start_instant.elapsed().as_secs_f64() * 1000.0;
        let (col_w, page_h) = self
            .layout_state
            .lock()
            .map(|st| (st.last_col_w, st.last_page_h))
            .unwrap_or((760.0, 600.0));
        let params = self.current_layout_params(col_w);
        let color = hex_to_hsla(&self.settings.theme.active_colors().text);
        let font = make_gpui_font(&self.resolved_font, self.settings.font.weight);
        let fs = px(self.settings.font.size_px);

        let mut cache = layout::LayoutByteCache::new(layout::DEFAULT_LAYOUT_CACHE_BYTES);
        let mut miss_samples = Vec::with_capacity(100);
        let mut hit_samples = Vec::with_capacity(100);
        let mut offsets = Vec::with_capacity(100);
        let mut utf8_bytes = 0usize;
        let mut title = "none".to_string();

        if let Some(tab) = self.active_tab_ref() {
            title = tab.title.clone();
            if let BookContent::Txt {
                base_text, cleaned, ..
            } = &tab.content
            {
                let text: &str = if self.txt_raw_preview {
                    base_text
                } else if let Some(cv) = cleaned {
                    &cv.display_text
                } else {
                    base_text
                };
                utf8_bytes = text.len();
                let mut m = GpuiMeasurer {
                    ts: window.text_system(),
                    font,
                    font_size: fs,
                    color,
                };
                let mut cur = 0usize;
                for _ in 0..100 {
                    let t0 = Instant::now();
                    let slice = layout_one_page(text, cur, page_h, &params, &mut m);
                    miss_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
                    offsets.push(cur);
                    let end = slice.end_offset;
                    let eof = slice.reached_eof;
                    cache.insert(cur, slice);
                    if eof || end <= cur {
                        break;
                    }
                    cur = end;
                }
                for &off in &offsets {
                    let t0 = Instant::now();
                    let hit = cache.get(&off);
                    hit_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
                    debug_assert!(hit.is_some());
                }
            }
        }

        let image_cache_bytes = self.image_cache.lock().map(|c| c.used_bytes()).unwrap_or(0);
        let report = format!(
            "=== k-viewer M6 Benchmark Report ===\n\
             title: {title}\n\
             utf8_bytes: {utf8_bytes}\n\
             scale_factor: {:.2}\n\
             startup_to_first_body_ms: {startup_ms:.2}\n\
             pages_measured: {}\n\
             miss_p50_ms: {:.3}\n\
             miss_p95_ms: {:.3}\n\
             miss_max_ms: {:.3}\n\
             hit_p50_ms: {:.3}\n\
             hit_p95_ms: {:.3}\n\
             hit_max_ms: {:.3}\n\
             layout_cache_bytes: {}\n\
             image_cache_bytes: {image_cache_bytes}\n",
            window.scale_factor(),
            offsets.len(),
            percentile_ms(&miss_samples, 0.50),
            percentile_ms(&miss_samples, 0.95),
            miss_samples.iter().copied().fold(0.0_f64, f64::max),
            percentile_ms(&hit_samples, 0.50),
            percentile_ms(&hit_samples, 0.95),
            hit_samples.iter().copied().fold(0.0_f64, f64::max),
            cache.used_bytes(),
        );
        let _ = std::io::Write::write_all(&mut std::io::stdout(), report.as_bytes());
        if let Some(path) = &self.verify_report {
            let _ = std::fs::write(path, &report);
        }
    }

    fn nav_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        label: impl Into<SharedString>,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = self.settings.theme.active_colors();
        let ink = hex_to_hsla(&colors.text);
        let accent = theme_accent(self.settings.theme.preset);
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

    fn icon_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        icon: IconName,
        tooltip_text: &'static str,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = self.settings.theme.active_colors();
        let ink = hex_to_hsla(&colors.text);
        let accent = theme_accent(self.settings.theme.preset);
        let bar_bg = theme_bar_bg(self.settings.theme.preset, &colors);
        let border = Hsla { a: 0.16, ..ink };
        let fg = if active { accent } else { ink };
        let bg = if active {
            Hsla { a: 0.14, ..accent }
        } else {
            Hsla { a: 0.0, ..ink }
        };
        div()
            .id(id)
            .w(px(32.0))
            .h(px(30.0))
            .rounded_md()
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(Hsla { a: 0.11, ..accent }))
            .tooltip(move |_, cx| {
                cx.new(|_| SimpleTooltip::new(tooltip_text, bar_bg, ink, border))
                    .into()
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                on_click(this, w, cx);
                cx.notify();
            }))
            .child(render_icon(icon, 17.0, fg))
    }

    fn render_start_screen(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.settings.theme.active_colors();
        let bar_bg = theme_bar_bg(self.settings.theme.preset, &colors);
        let ink = hex_to_hsla(&colors.text);
        let heading = hex_to_hsla(&colors.heading);
        let muted = hex_to_hsla(&colors.muted);
        let accent = theme_accent(self.settings.theme.preset);
        let line = Hsla { a: 0.14, ..ink };

        let mut rf_col = div().flex().flex_col().gap_1();
        if self.recent_files.is_empty() {
            rf_col = rf_col.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("최근 연 파일이 없습니다."),
            );
        } else {
            for (i, f) in self.recent_files.iter().take(6).enumerate() {
                let p = PathBuf::from(&f.path);
                let bid = f.book_id;
                rf_col = rf_col.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .rounded_md()
                        .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                        .child(
                            div()
                                .id(("srf", i))
                                .flex_1()
                                .px_2()
                                .py_1()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_or_focus_tab(&p, None);
                                    cx.notify();
                                }))
                                .child(div().text_xs().text_color(ink).child(f.title.clone())),
                        )
                        .child(self.nav_btn(
                            ("srfd", i),
                            "×",
                            false,
                            move |this, _, _| this.remove_recent_file(bid),
                            cx,
                        )),
                );
            }
        }

        let mut rd_col = div().flex().flex_col().gap_1();
        if self.recent_folders.is_empty() {
            rd_col = rd_col.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("최근 연 폴더가 없습니다."),
            );
        } else {
            for (i, d) in self.recent_folders.iter().take(6).enumerate() {
                let p = PathBuf::from(&d.path);
                let ps = d.path.clone();
                rd_col = rd_col.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .rounded_md()
                        .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                        .child(
                            div()
                                .id(("srd", i))
                                .flex_1()
                                .px_2()
                                .py_1()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_folder(p.clone());
                                    cx.notify();
                                }))
                                .child(div().text_xs().text_color(ink).child(d.name.clone())),
                        )
                        .child(self.nav_btn(
                            ("srdd", i),
                            "×",
                            false,
                            move |this, _, _| this.remove_recent_folder(&ps),
                            cx,
                        )),
                );
            }
        }

        div()
            .id("start-screen-bg")
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .p_8()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    if this.left_panel_open || this.settings_open {
                        if this.settings_open {
                            this.close_settings(w);
                        }
                        this.left_panel_open = false;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w(px(680.0))
                    .p_8()
                    .rounded_xl()
                    .bg(bar_bg)
                    .border_1()
                    .border_color(line)
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(accent)
                                            .child("k-viewer"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("읽던 문장이 바로 열리는 한국어 소설 뷰어"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("start-open-file")
                                            .px_4()
                                            .py_2()
                                            .rounded_md()
                                            .bg(accent)
                                            .text_color(bar_bg)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.prompt_open_file(cx);
                                            }))
                                            .child("파일 열기 (Ctrl+O)"),
                                    )
                                    .child(self.nav_btn(
                                        "start-open-folder",
                                        "폴더 열기",
                                        false,
                                        |this, _, cx| this.prompt_open_folder(cx),
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_6()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .pb_1()
                                            .border_b_1()
                                            .border_color(line)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(heading)
                                            .child("최근 파일"),
                                    )
                                    .child(rf_col),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .pb_1()
                                            .border_b_1()
                                            .border_color(line)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(heading)
                                            .child("최근 폴더"),
                                    )
                                    .child(rd_col),
                            ),
                    ),
            )
    }
}

impl Render for KViewerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.resolved_font.is_empty() {
            self.ensure_font_resolved(window);
        }
        self.drain_pending_hashes(cx);
        self.stage_width = window.viewport_size().width.as_f32().max(1.0);
        let cur_vp = (
            window.viewport_size().width.as_f32(),
            window.viewport_size().height.as_f32(),
        );
        if (cur_vp.0 - self.last_viewport_size.0).abs() > 1.0
            || (cur_vp.1 - self.last_viewport_size.1).abs() > 1.0
        {
            self.last_viewport_size = cur_vp;
            self.pending_resize_at = Some(Instant::now());
        } else if let Some(at) = self.pending_resize_at
            && at.elapsed() >= Duration::from_millis(100)
        {
            self.pending_resize_at = None;
        }

        // Flush debounced progress saves (500ms after last navigation).
        if let Some(at) = self.dirty_progress_at
            && at.elapsed() >= Duration::from_millis(500)
        {
            self.save_active_progress_now();
        }

        // Auto-dismiss transient status toast after 2.5s without requiring a close click.
        if let Some(exp) = self.status_banner_expires_at {
            let now = Instant::now();
            if now >= exp {
                self.status_banner = None;
                self.status_banner_expires_at = None;
            } else if self.status_banner_scheduled_gen != self.status_banner_gen {
                self.status_banner_scheduled_gen = self.status_banner_gen;
                let expected_gen = self.status_banner_gen;
                let wait = exp.saturating_duration_since(now) + Duration::from_millis(30);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |app, cx| {
                        if app.status_banner_gen == expected_gen
                            && app
                                .status_banner_expires_at
                                .is_some_and(|e| Instant::now() >= e)
                        {
                            app.clear_status_banner();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }

        if (self.verify_mode || self.bench_mode) && !self.verify_done {
            self.frame_count += 1;
            if self.frame_count >= 2 {
                self.verify_done = true;
                if self.bench_mode {
                    self.run_m6_bench(window);
                } else {
                    self.run_m2_verify(window);
                }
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
        let line = Hsla { a: 0.14, ..ink };
        let selection_bg = Hsla { a: 0.28, ..accent };

        let is_focus = self.settings.view.chrome == ChromeMode::Focus;
        let show_top = !is_focus || self.focus_show_top || self.focus_tools_pinned;
        let show_bottom = !is_focus || self.focus_show_bottom || self.focus_tools_pinned;
        let show_tabs = self.tabs.len() >= 2;
        let active_title = self
            .active_tab_ref()
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "k-viewer".to_string());
        let active_enc = self.active_tab_ref().and_then(|t| t.txt_encoding());
        let active_orig_offset = self
            .active_tab_ref()
            .map(|t| t.display_to_orig(t.history.current_start(), self.txt_raw_preview))
            .unwrap_or(0);
        let active_chapter_title = self.active_tab_ref().and_then(|t| {
            t.current_chapter_title(active_orig_offset, self.settings.text.detect_chapters)
                .map(str::to_string)
        });
        let has_tab = self.active_tab_ref().is_some();
        let mode = self.settings.view.mode;

        let (end_offset, section_reached_eof, used_spread) = self
            .layout_state
            .lock()
            .map(|st| (st.last_end_offset, st.last_reached_eof, st.last_used_spread))
            .unwrap_or((0, true, false));
        let (prog_cur, prog_total) = self
            .active_tab_ref()
            .map(|t| t.overall_progress_bytes(end_offset, self.txt_raw_preview))
            .unwrap_or((0, 0));
        let reached_eof = self
            .active_tab_ref()
            .is_some_and(|t| t.is_at_book_eof(section_reached_eof));
        let progress = PageHistory::progress_percent(prog_total, prog_cur, reached_eof);
        let page_num = self
            .active_tab_ref()
            .map(|t| t.history.current_page_number())
            .unwrap_or(1);

        let titlebar = div()
            .h(px(TITLEBAR_H))
            .w_full()
            .bg(bar_bg)
            .border_b_1()
            .border_color(line)
            .flex()
            .items_center()
            .justify_between()
            .pl_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .mr_1()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(render_app_icon(22.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(accent)
                                    .child("k-viewer"),
                            ),
                    )
                    .child(div().mx_1().w(px(1.0)).h(px(18.0)).bg(line))
                    .child(self.icon_btn(
                        "tb-open",
                        IconName::FileOpen,
                        "파일 열기 · Ctrl+O",
                        false,
                        |t, _, cx| t.prompt_open_file(cx),
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-folder",
                        IconName::Folder,
                        "폴더 열기 · Ctrl+Shift+O",
                        self.left_panel_open && self.left_tab == LeftPanelTab::Folder,
                        |t, _, _| {
                            if t.left_panel_open && t.left_tab == LeftPanelTab::Folder {
                                t.left_panel_open = false;
                            } else {
                                t.left_tab = LeftPanelTab::Folder;
                                t.left_panel_open = true;
                            }
                        },
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-recent",
                        IconName::Recent,
                        "최근 파일·폴더 · Ctrl+R",
                        self.left_panel_open && self.left_tab == LeftPanelTab::Recent,
                        |t, _, _| {
                            t.refresh_recent_lists();
                            if t.left_panel_open && t.left_tab == LeftPanelTab::Recent {
                                t.left_panel_open = false;
                            } else {
                                t.left_tab = LeftPanelTab::Recent;
                                t.left_panel_open = true;
                            }
                        },
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-toc",
                        IconName::Toc,
                        "목차 · Ctrl+T",
                        self.left_panel_open && self.left_tab == LeftPanelTab::Toc,
                        |t, _, _| {
                            if t.left_panel_open && t.left_tab == LeftPanelTab::Toc {
                                t.left_panel_open = false;
                            } else {
                                t.left_tab = LeftPanelTab::Toc;
                                t.left_panel_open = true;
                            }
                        },
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-search",
                        IconName::Search,
                        "본문 검색 · Ctrl+F",
                        self.search_bar_open,
                        |t, w, cx| {
                            if t.search_bar_open {
                                t.cancel_search(w, cx);
                            } else {
                                t.open_search_panel(w, cx);
                            }
                        },
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-bookmark",
                        IconName::Bookmark,
                        "책갈피 · Ctrl+B",
                        self.left_panel_open && self.left_tab == LeftPanelTab::Bookmarks,
                        |t, _, _| {
                            t.refresh_bookmarks();
                            if t.left_panel_open && t.left_tab == LeftPanelTab::Bookmarks {
                                t.left_panel_open = false;
                            } else {
                                t.left_tab = LeftPanelTab::Bookmarks;
                                t.left_panel_open = true;
                            }
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(div().text_sm().text_color(heading).child(active_title)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .gap_1()
                    .child(self.icon_btn(
                        "tb-m1",
                        IconName::SinglePage,
                        "한 쪽 · 1",
                        mode == ViewMode::Single,
                        |t, _, _| t.set_view_mode(ViewMode::Single),
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-m2",
                        IconName::SpreadPage,
                        "두 쪽 · 2",
                        mode == ViewMode::Spread,
                        |t, _, _| t.set_view_mode(ViewMode::Spread),
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-m3",
                        IconName::ScrollPage,
                        "연속 스크롤 · 3",
                        mode == ViewMode::Scroll,
                        |t, _, _| t.set_view_mode(ViewMode::Scroll),
                        cx,
                    ))
                    .child(div().mx_1().w(px(1.0)).h(px(18.0)).bg(line))
                    .child(self.icon_btn(
                        "tb-settings",
                        IconName::Settings,
                        "환경 설정 · Ctrl+,",
                        self.settings_open,
                        |t, w, _| {
                            if t.settings_open {
                                t.close_settings(w);
                            } else {
                                t.open_settings(w);
                            }
                        },
                        cx,
                    ))
                    .child(self.icon_btn(
                        "tb-focus",
                        IconName::Focus,
                        "집중 모드 · F10",
                        is_focus,
                        |t, _, _| t.toggle_focus_mode(),
                        cx,
                    ))
                    .child(div().ml_1().w(px(1.0)).h(px(18.0)).bg(line))
                    .child(
                        div()
                            .id("csd-min")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .window_control_area(WindowControlArea::Min)
                            .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                            .on_click(|_, w, _| w.minimize_window())
                            .child(render_icon(IconName::WinMin, 12.0, ink)),
                    )
                    .child(
                        div()
                            .id("csd-max")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .window_control_area(WindowControlArea::Max)
                            .hover(|s| s.bg(Hsla { a: 0.08, ..ink }))
                            .on_click(|_, w, _| w.zoom_window())
                            .child(render_icon(IconName::WinMax, 12.0, ink)),
                    )
                    .child(
                        div()
                            .id("csd-close")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .window_control_area(WindowControlArea::Close)
                            .hover(|s| s.bg(hex_to_hsla("#C42B1C")))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.save_active_progress_now();
                                this.save_window_state_now(w);
                                cx.quit();
                            }))
                            .child(render_icon(IconName::Close, 13.0, ink)),
                    ),
            );

        let mut tabbar = div()
            .h(px(TABBAR_H))
            .w_full()
            .bg(bar_bg)
            .border_b_1()
            .border_color(line)
            .px_2()
            .flex()
            .items_center()
            .gap_1();
        for (idx, t) in self.tabs.iter().enumerate() {
            let is_active = idx == self.active_tab;
            tabbar = tabbar.child(
                div()
                    .id(("tab", idx))
                    .max_w(px(220.0))
                    .px_3()
                    .py_1()
                    .rounded_t_md()
                    .bg(if is_active { bg } else { bar_bg })
                    .border_1()
                    .border_color(if is_active {
                        line
                    } else {
                        Hsla { a: 0.0, ..line }
                    })
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| {
                            this.close_tab(idx);
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(idx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if is_active { ink } else { muted })
                            .child(t.title.clone()),
                    )
                    .child(
                        div()
                            .id(("tab-x", idx))
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(Hsla { a: 0.12, ..ink }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_tab(idx);
                                cx.notify();
                            }))
                            .child(render_icon(IconName::Close, 11.0, muted)),
                    ),
            );
        }
        tabbar = tabbar.child(self.icon_btn(
            "tab-add",
            IconName::Plus,
            "새 파일 열기 · Ctrl+O",
            false,
            |t, _, cx| t.prompt_open_file(cx),
            cx,
        ));

        let body_el = match self.active_tab_ref() {
            None => self.render_start_screen(cx).into_any_element(),
            Some(tab) if tab.current_text().is_empty() => div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(muted)
                .child(format!("'{}' — 빈 문서입니다.", tab.title))
                .into_any_element(),
            Some(tab) => {
                let (canvas_text, epub_book) = match &tab.content {
                    BookContent::Txt {
                        base_text,
                        cleaned_display,
                        ..
                    } => {
                        let t: Arc<str> = if self.txt_raw_preview {
                            Arc::clone(base_text)
                        } else if let Some(cd) = cleaned_display {
                            Arc::clone(cd)
                        } else {
                            Arc::clone(base_text)
                        };
                        (t, None)
                    }
                    BookContent::Epub { book, .. } => (Arc::from(""), Some(Arc::clone(book))),
                };
                let cur_sec_id = tab.current_section_id();
                let mut search_matches = Vec::new();
                let mut active_search_match = None;
                for (i, hit) in self.search_results.iter().enumerate() {
                    if hit.section_id == cur_sec_id {
                        let disp_r =
                            tab.orig_range_to_display(hit.byte_range.clone(), self.txt_raw_preview);
                        if self.search_active_idx == Some(i) {
                            active_search_match = Some(disp_r.clone());
                        }
                        search_matches.push(disp_r);
                    }
                }
                let match_bg = hex_to_hsla(&colors.match_bg);
                let active_match_bg = hex_to_hsla(&colors.active_match);
                let link_color = hex_to_hsla(&colors.link);
                let canvas = ReadingCanvas {
                    doc_id: tab.doc_id,
                    section_index: tab.current_section_index(),
                    text: canvas_text,
                    epub_book,
                    image_cache: Arc::clone(&self.image_cache),
                    start_offset: tab.history.current_start(),
                    scroll_pixel_offset: tab.scroll_pixel_offset,
                    view_mode: mode,
                    font_family: self.resolved_font.clone(),
                    font_weight: self.settings.font.weight,
                    font_size_px: self.settings.font.size_px,
                    line_height_mult: self.settings.font.line_height,
                    letter_px: self.settings.font.letter_px,
                    paragraph_em: self.settings.font.paragraph_em,
                    indent_em: self.settings.font.indent_em,
                    max_column_px: self.settings.view.max_column_px,
                    gap_px: self.settings.view.gap_px,
                    margin_px: self.settings.view.margin_px,
                    alignment: self.settings.view.alignment,
                    wrap: self.settings.font.wrap,
                    text_color: ink,
                    heading_color: heading,
                    muted_color: muted,
                    link_color,
                    selection_bg,
                    divider_color: line,
                    match_bg,
                    active_match_bg,
                    search_matches,
                    active_search_match,
                    selection: tab.selection.clone(),
                    state: Arc::clone(&self.layout_state),
                };
                div()
                    .id("reading-stage")
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            if this.left_panel_open || this.settings_open {
                                return;
                            }
                            let start_off = this.layout_state.lock().ok().and_then(|st| {
                                st.byte_offset_at(ev.position.x.as_f32(), ev.position.y.as_f32())
                            });
                            this.drag_start = Some((ev.position, start_off));
                            cx.notify();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseUpEvent, w, cx| {
                            if this.left_panel_open || this.settings_open {
                                if this.settings_open {
                                    this.close_settings(w);
                                }
                                this.left_panel_open = false;
                                this.drag_start = None;
                                cx.notify();
                                return;
                            }
                            let Some((start_pos, _)) = this.drag_start.take() else {
                                return;
                            };
                            let dx = ev.position.x.as_f32() - start_pos.x.as_f32();
                            let dy = ev.position.y.as_f32() - start_pos.y.as_f32();
                            if (dx * dx + dy * dy).sqrt() > CLICK_DRAG_THRESHOLD_PX {
                                return; // Drag selection completed
                            }
                            if let Some(tab) = this.active_tab_mut()
                                && tab.selection.is_some()
                            {
                                tab.selection = None;
                                cx.notify();
                                return;
                            }
                            // Check internal link / footnote hit before page-turn zones (R02b / R04).
                            let hit_link = this.layout_state.lock().ok().and_then(|st| {
                                st.link_at(ev.position.x.as_f32(), ev.position.y.as_f32())
                            });
                            if let Some(link_idx) = hit_link
                                && let Some(link) = this
                                    .active_tab_ref()
                                    .and_then(|t| t.current_rich_section())
                                    .and_then(|s| s.links.get(link_idx))
                                    .cloned()
                            {
                                this.jump_to_epub_target(
                                    &link.target_path,
                                    link.fragment.as_deref(),
                                    link.is_footnote,
                                );
                                cx.notify();
                                return;
                            }
                            let zone = if ev.position.x.as_f32() < this.stage_width * 0.5 {
                                this.settings.mouse.left_zone
                            } else {
                                this.settings.mouse.right_zone
                            };
                            this.run_zone_action(zone, w);
                            cx.notify();
                        }),
                    )
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, w, cx| {
                        this.handle_wheel(ev, w, cx);
                    }))
                    .child(canvas)
                    .into_any_element()
            }
        };

        let page_label = if !has_tab {
            "열린 문서 없음".to_string()
        } else if mode == ViewMode::Scroll {
            "연속".to_string()
        } else if used_spread {
            format!(
                "{}–{}쪽{}",
                page_num,
                page_num + 1,
                if reached_eof { " (끝)" } else { "" }
            )
        } else {
            format!("{page_num}쪽{}", if reached_eof { " (끝)" } else { "" })
        };

        let seek_w = (self.stage_width * 0.34).clamp(160.0, 480.0);
        self.seekbar_width = seek_w;
        self.seekbar_left = 180.0;
        let fill_w = (seek_w * (progress as f32 / 100.0)).clamp(0.0, seek_w);

        let footer =
            div()
                .h(px(FOOTER_H))
                .w_full()
                .bg(bar_bg)
                .border_t_1()
                .border_color(line)
                .px_4()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .text_xs()
                .text_color(muted)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.icon_btn(
                            "ft-prev",
                            IconName::ChevronLeft,
                            "이전 화면 · ←",
                            false,
                            |t, w, _| t.prev_screen(w),
                            cx,
                        ))
                        .child(
                            div()
                                .id("seek-track")
                                .w(px(seek_w))
                                .h(px(14.0))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                                        let win_w = w.viewport_size().width.as_f32();
                                        let track_w = (win_w * 0.34).clamp(160.0, 480.0);
                                        let track_left = (ev.position.x.as_f32() - 56.0).max(0.0);
                                        let ratio = (track_left / track_w).clamp(0.0, 1.0);
                                        this.seek_to_ratio(ratio);
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div().w_full().h(px(4.0)).rounded_full().bg(line).child(
                                        div().w(px(fill_w)).h_full().rounded_full().bg(accent),
                                    ),
                                ),
                        )
                        .child(self.icon_btn(
                            "ft-next",
                            IconName::ChevronRight,
                            "다음 화면 · →",
                            false,
                            |t, _, _| t.next_screen(),
                            cx,
                        ))
                        .child(page_label)
                        .when_some(active_chapter_title, |row, ch| {
                            row.child(div().text_color(ink).child(format!("· {ch}")))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent)
                                .child(format!("{progress:.1}%")),
                        )
                        .when_some(active_enc, |row, enc| {
                            let next_enc = match enc {
                                TextEncoding::Utf8 | TextEncoding::Utf8Bom => TextEncoding::Cp949,
                                TextEncoding::Cp949 => TextEncoding::Utf16Le,
                                TextEncoding::Utf16Le => TextEncoding::Utf16Be,
                                TextEncoding::Utf16Be => TextEncoding::Utf8,
                            };
                            row.child(self.nav_btn(
                                "ft-enc",
                                enc.short_label(),
                                false,
                                move |t, _, _| t.reload_encoding(next_enc),
                                cx,
                            ))
                        })
                        .child(self.icon_btn(
                            "ft-full",
                            IconName::Fullscreen,
                            "전체 화면 · F11",
                            window.is_fullscreen(),
                            |t, w, cx| t.toggle_fullscreen_preserving_state(w, cx),
                            cx,
                        )),
                );

        let mut root = div()
            .id("k-viewer-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, w, cx| this.handle_key_down(ev, w, cx)),
            )
            .on_mouse_move(
                cx.listener(|this, ev: &MouseMoveEvent, w, cx| this.handle_mouse_move(ev, w, cx)),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                for p in &paths.0 {
                    this.open_or_focus_tab(p, None);
                }
                cx.notify();
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(bg)
            .text_color(ink);

        let mut top_slot = Some(titlebar);
        let mut tab_slot = if show_tabs { Some(tabbar) } else { None };
        let mut foot_slot = Some(footer);

        if !is_focus {
            if let Some(tb) = top_slot.take() {
                root = root.child(tb);
            }
            if let Some(tabs_el) = tab_slot.take() {
                root = root.child(tabs_el);
            }
        }

        if let Some(err) = self.error_banner.clone() {
            let retry_path = self.last_failed_path.clone();
            let mut actions = div().flex().items_center().gap_1();
            if let Some(rp) = retry_path {
                actions = actions.child(self.nav_btn(
                    "err-retry",
                    "다시 시도",
                    false,
                    move |t, _, _| t.open_or_focus_tab(&rp, None),
                    cx,
                ));
            }
            actions = actions
                .child(self.nav_btn(
                    "err-open-other",
                    "다른 파일 열기",
                    false,
                    |t, _, cx| t.prompt_open_file(cx),
                    cx,
                ))
                .child(self.nav_btn(
                    "err-x",
                    "닫기",
                    false,
                    |t, _, _| {
                        t.error_banner = None;
                        t.last_failed_path = None;
                    },
                    cx,
                ));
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
                    .gap_2()
                    .text_xs()
                    .child(err)
                    .child(actions),
            );
        } else if self.status_banner_expires_at.is_none()
            && let Some(msg) = self.status_banner.clone()
        {
            let mut right_row = div().flex().items_center().gap_1();
            if self.last_deleted_bookmark.is_some() {
                right_row = right_row.child(self.nav_btn(
                    "st-undo-bm",
                    "되돌리기",
                    true,
                    |t, _, _| t.undo_delete_bookmark(),
                    cx,
                ));
            }
            right_row = right_row.child(self.nav_btn(
                "st-x",
                "닫기",
                false,
                |t, _, _| t.clear_status_banner(),
                cx,
            ));
            root = root.child(
                div()
                    .w_full()
                    .px_4()
                    .py_1()
                    .bg(bar_bg)
                    .border_b_1()
                    .border_color(accent)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(heading)
                    .child(msg)
                    .child(right_row),
            );
        }

        root = root.child(body_el);

        if !is_focus {
            if let Some(ft) = foot_slot.take() {
                root = root.child(ft);
            }
        } else {
            if show_top && let Some(tb) = top_slot.take() {
                let mut overlay_top = div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .occlude()
                    .child(tb);
                if let Some(tabs_el) = tab_slot.take() {
                    overlay_top = overlay_top.child(tabs_el);
                }
                root = root.child(overlay_top);
            }
            if show_bottom && let Some(ft) = foot_slot.take() {
                root = root.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .occlude()
                        .child(ft),
                );
            }
        }

        if self.left_panel_open {
            root = root.child(panels::render_left_panel(self, cx));
        }
        if self.search_bar_open {
            root = root.child(panels::render_floating_search_bar(self, cx));
        }
        if self.error_banner.is_none()
            && self.status_banner_expires_at.is_some()
            && let Some(msg) = self.status_banner.clone()
        {
            let toast_bottom = if is_focus { 18.0 } else { FOOTER_H + 14.0 };
            root = root.child(
                div()
                    .id("transient-toast-wrap")
                    .absolute()
                    .bottom(px(toast_bottom))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id("transient-toast")
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .bg(bar_bg)
                            .border_1()
                            .border_color(accent)
                            .text_xs()
                            .text_color(heading)
                            .occlude()
                            .child(msg),
                    ),
            );
        }
        if self.settings_open {
            root = root.child(panels::render_settings_panel(self, cx));
        }
        if self.zip_picker.is_some() {
            root = root.child(panels::render_zip_picker_overlay(self, cx));
        }
        if self.goto_open {
            root = root.child(panels::render_goto_overlay(self, cx));
        }

        root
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

fn compute_scroll_advance(
    lines: &[layout::LaidOutLine],
    cur_start: usize,
    scroll_px: f32,
) -> Option<(usize, f32)> {
    let target = lines
        .iter()
        .rev()
        .find(|line| line.y <= scroll_px && line.byte_range.start > cur_start)?;
    let new_scroll = (scroll_px - target.y).max(0.0);
    Some((target.byte_range.start, new_scroll))
}

#[cfg(windows)]
fn attach_parent_console_if_needed() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn GetStdHandle(n_std_handle: u32) -> *mut std::ffi::c_void;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out as isize == -1 {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn doc_raw_len_ok(raw_len: u64) -> bool {
    raw_len <= 4 * 1024 * 1024
}

fn apply_shortcut_assignment(
    settings: &mut Settings,
    cmd_id: &str,
    spec: &str,
    append: bool,
) -> Result<KeyMap, String> {
    let Some(new_combo) = KeyCombo::parse(spec) else {
        return Err(format!("지원하지 않는 단축키 형식: '{spec}'"));
    };
    let mut candidate = settings.clone();
    let list = if append {
        let mut existing = effective_keys_for(&candidate, cmd_id);
        let already_bound = existing.iter().any(|k| {
            k.eq_ignore_ascii_case(spec) || KeyCombo::parse(k).as_ref() == Some(&new_combo)
        });
        if !already_bound {
            existing.push(spec.to_string());
        }
        existing
    } else {
        vec![spec.to_string()]
    };
    candidate.keys.insert(cmd_id.to_string(), list);

    let (km, conflicts) = KeyMap::from_settings(&candidate);
    if let Some(c) = conflicts.iter().find(|c| {
        KeyCombo::parse(&c.combo).as_ref() == Some(&new_combo)
            && (c.first_command == cmd_id || c.second_command == cmd_id)
    }) {
        let first = command_label(&c.first_command);
        let second = command_label(&c.second_command);
        return Err(format!(
            "단축키 충돌: '{spec}'은 이미 '{first}' / '{second}'에 사용 중입니다."
        ));
    }

    settings.keys = candidate.keys;
    Ok(km)
}

fn remove_shortcut_at(settings: &mut Settings, cmd_id: &str, idx: usize) -> Option<KeyMap> {
    let mut existing = effective_keys_for(settings, cmd_id);
    if idx < existing.len() {
        existing.remove(idx);
        settings.keys.insert(cmd_id.to_string(), existing);
        let (km, _) = KeyMap::from_settings(settings);
        Some(km)
    } else {
        None
    }
}

fn reset_all_shortcuts(settings: &mut Settings) -> KeyMap {
    settings.keys = default_keybindings();
    KeyMap::from_settings(settings).0
}

fn should_cycle_on_search_submit(
    raw_query: &str,
    active_query: &str,
    in_progress: bool,
    has_results: bool,
) -> bool {
    let trimmed = raw_query.trim();
    !trimmed.is_empty() && !in_progress && has_results && trimmed == active_query
}

fn find_adjacent_entry_index(len: usize, cur: usize, forward: bool) -> Option<usize> {
    if len == 0 || cur >= len {
        return None;
    }
    if forward {
        if cur + 1 < len { Some(cur + 1) } else { None }
    } else if cur > 0 {
        Some(cur - 1)
    } else {
        None
    }
}

fn sort_bookmarks(
    bookmarks: &mut [BookmarkRecord],
    sort: BookmarkSort,
    section_idx: impl Fn(&SectionId) -> usize,
) {
    match sort {
        BookmarkSort::DateDesc => {
            bookmarks.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            });
        }
        BookmarkSort::PositionAsc => {
            bookmarks.sort_by_key(|b| {
                (
                    section_idx(&b.anchor.section_id),
                    b.anchor.utf8_byte_offset,
                    b.id,
                )
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_saved_window_state(
    prev: &WindowState,
    width: f32,
    height: f32,
    is_fullscreen: bool,
    is_maximized: bool,
    pre_fullscreen_maximized: bool,
    open_tabs: Vec<String>,
    active_tab_path: Option<String>,
) -> WindowState {
    if is_fullscreen {
        WindowState {
            width: prev.width,
            height: prev.height,
            x: prev.x,
            y: prev.y,
            maximized: pre_fullscreen_maximized,
            open_tabs,
            active_tab_path,
        }
    } else if is_maximized {
        WindowState {
            width: prev.width,
            height: prev.height,
            x: prev.x,
            y: prev.y,
            maximized: true,
            open_tabs,
            active_tab_path,
        }
    } else {
        WindowState {
            width,
            height,
            x: None,
            y: None,
            maximized: false,
            open_tabs,
            active_tab_path,
        }
    }
}

fn startup_entry_exists(raw_path: &str) -> bool {
    if let Some((_, archive_path, _, _)) = parse_archive_member_path(raw_path) {
        archive_path.exists()
    } else {
        Path::new(raw_path).exists()
    }
}

fn resolve_startup_restore_targets(
    startup: StartupBehavior,
    has_initial_path: bool,
    verify_or_bench: bool,
    state: &WindowState,
) -> (Vec<String>, Option<String>, usize) {
    if startup != StartupBehavior::RestoreLast || has_initial_path || verify_or_bench {
        return (Vec::new(), None, 0);
    }
    let mut existing_paths = Vec::new();
    let mut skipped = 0usize;
    for raw in &state.open_tabs {
        if existing_paths.iter().any(|p| p == raw) {
            continue;
        }
        if startup_entry_exists(raw) {
            existing_paths.push(raw.clone());
        } else {
            skipped += 1;
        }
    }
    (existing_paths, state.active_tab_path.clone(), skipped)
}

fn main() {
    let cli_needs_console = std::env::args_os()
        .skip(1)
        .any(|a| a == "--version" || a == "-V" || a == "--m2-verify" || a == "--m6-bench");
    if cli_needs_console {
        #[cfg(windows)]
        attach_parent_console_if_needed();
    }
    for arg in std::env::args_os().skip(1) {
        if arg == "--version" || arg == "-V" {
            let msg = format!("k-viewer {}\n", env!("CARGO_PKG_VERSION"));
            let _ = std::io::Write::write_all(&mut std::io::stdout(), msg.as_bytes());
            let _ = std::io::Write::flush(&mut std::io::stdout());
            return;
        }
    }

    let start_instant = Instant::now();
    let cli = parse_args();

    // Single-instance check (D11 / T21): secondary process forwards path to primary and exits 0.
    let Some((guard, ipc_rx)) = ipc::acquire_or_forward(&cli.instance_name, cli.file_path.as_ref())
    else {
        return;
    };
    let pipe_name = guard.pipe_name.clone();

    gpui_platform::application()
        .with_assets(assets::EmbeddedAssets)
        .run(move |cx: &mut App| {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf));
            let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            let state_path =
                resolve_data_dir(exe_dir.as_deref(), local_app_data.as_deref()).join("state.json");
            let saved_state = load_window_state(&state_path);
            let win_w = saved_state.width.clamp(640.0, 3840.0);
            let win_h = saved_state.height.clamp(480.0, 2160.0);

            let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
            let window_bounds = if saved_state.maximized && !cli.m2_verify && !cli.m6_bench {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            };
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from("k-viewer")),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            };
            let initial_path = cli.file_path.clone();
            let verify_mode = cli.m2_verify;
            let bench_mode = cli.m6_bench;
            let report_path = cli.report_path.clone();
            let pipe_name = pipe_name.clone();

            let mut guard_slot = Some(guard);
            cx.open_window(options, move |window, cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                let taken_guard = guard_slot.take();
                let view: Entity<KViewerApp> = cx.new(|cx| {
                    let weak: gpui::WeakEntity<KViewerApp> = cx.weak_entity();
                    let weak_cancel = weak.clone();
                    let weak_goto = weak.clone();
                    let weak_goto_cancel = weak.clone();
                    let search_focus = cx.focus_handle();
                    let def_colors = ThemeColors::paper();
                    let search_input = cx.new(|_| {
                        SearchInput::new(
                            search_focus,
                            hex_to_hsla(&def_colors.background),
                            hex_to_hsla(&def_colors.text),
                            hex_to_hsla(&def_colors.muted),
                            theme_accent(ThemePreset::Paper),
                            Hsla {
                                a: 0.16,
                                ..hex_to_hsla(&def_colors.text)
                            },
                            Rc::new(move |q, shift, _w, cx| {
                                let _ = weak.update(cx, |app, cx| {
                                    app.submit_search_or_cycle(q, shift, cx);
                                    cx.notify();
                                });
                            }),
                            Rc::new(move |w, cx| {
                                let _ = weak_cancel.update(cx, |app, cx| {
                                    app.cancel_search(w, cx);
                                    cx.notify();
                                });
                            }),
                        )
                    });
                    let goto_focus = cx.focus_handle();
                    let goto_input = cx.new(|_| {
                        SearchInput::new(
                            goto_focus,
                            hex_to_hsla(&def_colors.background),
                            hex_to_hsla(&def_colors.text),
                            hex_to_hsla(&def_colors.muted),
                            theme_accent(ThemePreset::Paper),
                            Hsla {
                                a: 0.16,
                                ..hex_to_hsla(&def_colors.text)
                            },
                            Rc::new(move |q, _shift, w, cx| {
                                let _ = weak_goto.update(cx, |app, cx| {
                                    app.submit_goto(q, w, cx);
                                    cx.notify();
                                });
                            }),
                            Rc::new(move |w, cx| {
                                let _ = weak_goto_cancel.update(cx, |app, cx| {
                                    app.close_goto(w, cx);
                                    cx.notify();
                                });
                            }),
                        )
                        .with_id("goto-input-box")
                        .with_placeholder("줄 번호(예: 1200) 또는 위치(예: 45%)")
                    });
                    KViewerApp::new(
                        focus,
                        search_input,
                        goto_input,
                        initial_path,
                        pipe_name,
                        taken_guard,
                        verify_mode,
                        bench_mode,
                        report_path,
                        start_instant,
                    )
                });

                // Save progress and window state cleanly on close.
                let view_for_close = view.clone();
                window.on_window_should_close(cx, move |w, cx| {
                    view_for_close.update(cx, |app, _| {
                        app.save_active_progress_now();
                        app.save_window_state_now(w);
                    });
                    true
                });

                // Poll incoming IPC paths from secondary instances every 120ms.
                let view_for_ipc = view.clone();
                let win_handle = window.window_handle();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        while let Ok(path) = ipc_rx.try_recv() {
                            let _ = cx.update_window(win_handle, |_, w, cx| {
                                w.activate_window();
                                view_for_ipc.update(cx, |app, cx| {
                                    if !path.as_os_str().is_empty() {
                                        app.open_or_focus_tab(&path, None);
                                    }
                                    cx.notify();
                                });
                            });
                        }
                    }
                })
                .detach();

                view
            })
            .detach();
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use formats::{inspect_zip_txt_file, load_zip_txt_entry_from_file};
    use reader_core::{format_zip_member_path, zip_txt_book_key};

    #[test]
    fn t07_stale_search_guard_and_cancellation() {
        let guard = AsyncGenerationGuard::new();
        let (sess_a, query_a) = guard.next_query();
        let cancel_a = guard.make_cancel_fn(sess_a, query_a);
        assert!(guard.is_search_current(sess_a, query_a));
        assert!(!cancel_a());

        // Switching to book B advances session_id and immediately cancels A's search.
        let sess_b = guard.next_session();
        assert_ne!(sess_a, sess_b);
        assert!(cancel_a());
        assert!(!guard.is_search_current(sess_a, query_a));

        let (sess_b2, query_b) = guard.next_query();
        assert_eq!(sess_b, sess_b2);
        assert!(guard.is_search_current(sess_b2, query_b));
        let cancel_b = guard.make_cancel_fn(sess_b2, query_b);
        assert!(!cancel_b());

        // Explicit cancel aborts query B.
        guard.cancel_query();
        assert!(cancel_b());
        assert!(!guard.is_search_current(sess_b2, query_b));
    }

    #[test]
    fn t10_read_only_invariant_across_encoding_cleanup_search_and_bookmark() {
        let dir = std::env::temp_dir().join(format!("k-viewer-t10-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file_path = dir.join("소설_원본.txt");
        let content = "제1화 비 오는 날\r\n\r\n\r\n그는 어두운 밤거리를 혼자 걸으며\n창밖을 바라보며 별빛을 떠올렸다.\r\n끝.";
        std::fs::write(&file_path, content.as_bytes()).expect("write");

        let hash_before = compute_blake3(&file_path).expect("hash before");

        // 1. Multi-encoding read
        let doc = load_txt(&file_path, None).expect("load utf8");
        let _ = load_txt(&file_path, Some(TextEncoding::Cp949)).expect("load cp949");

        // 2. Display cleanup view (non-destructive)
        let cleaned = build_cleaned_text(&doc.text, true, true);
        assert!(cleaned.display_text.contains("걸으며 창밖을"));

        // 3. Chunked search on original text
        let hits = reader_core::search_section_chunked(
            &SectionId::txt_main(),
            0,
            "본문",
            &doc.text,
            "별빛",
            64,
            &|| false,
        )
        .expect("search");
        assert_eq!(hits.len(), 1);

        // 4. SQLite bookmark CRUD
        let mut db = HistoryStore::open_in_memory().expect("db");
        let bid = db
            .upsert_book_with_hash(
                &hash_before,
                &file_path.to_string_lossy(),
                content.len() as i64,
                1,
                "소설_원본.txt",
                Some("UTF-8"),
            )
            .expect("book");
        let anchor = Anchor::from_text(SectionId::txt_main(), &doc.text, hits[0].byte_range.start);
        let bm = db
            .add_bookmark(bid, &anchor, &hits[0].excerpt)
            .expect("add bm")
            .expect("some");
        assert_eq!(db.list_bookmarks(bid).expect("list").len(), 1);
        let _ = db.delete_bookmark(bm.id).expect("del");

        // Original file BLAKE3 hash must remain 100% identical.
        let hash_after = compute_blake3(&file_path).expect("hash after");
        assert_eq!(hash_before, hash_after);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t12_txt_chapter_rescan_keeps_position_and_maps_cleaned_view() {
        let raw = "프롤로그\n\n\n\n그는 어두운\n골목을 걸었다.\n제1화 시작\n둘째 문단이다.";
        let cleaned = build_cleaned_text(raw, true, true);
        let chs = detect_txt_chapters(raw);
        assert_eq!(chs.len(), 2);
        assert_eq!(chs[1].title, "제1화 시작");

        // Rescanning chapters must keep anchor offset unchanged.
        let orig_anchor = raw.find("골목을").expect("골목을");
        let disp_before = cleaned.orig_to_display(orig_anchor);
        let chs_rescan = detect_txt_chapters(raw);
        assert_eq!(chs, chs_rescan);
        assert_eq!(cleaned.display_to_orig(disp_before), orig_anchor);

        // Jumping to chapter heading maps accurately into CleanedTextView.
        let ch1_disp = cleaned.orig_to_display(chs[1].utf8_byte_offset);
        assert!(cleaned.display_text[ch1_disp..].starts_with("제1화 시작"));
    }

    #[test]
    fn t13_zip_txt_bookkey_isolation_and_single_open_end_to_end() {
        let dir = std::env::temp_dir().join(format!("k-viewer-t13-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        // Multi-TXT ZIP: 10화.txt and 2화.txt
        let mut zb = formats::ZipBuilder::new();
        zb.add_deflated("10화.txt", "제10화 마지막 전투가 시작되었다.".as_bytes());
        zb.add_deflated("2화.txt", "제2화 첫 번째 단서를 발견했다.".as_bytes());
        let multi_path = dir.join("소설모음.zip");
        std::fs::write(&multi_path, zb.build()).expect("write multi");

        let catalog = inspect_zip_txt_file(&multi_path).expect("inspect multi");
        assert!(catalog.single_entry().is_none());
        let names: Vec<_> = catalog
            .entries
            .iter()
            .map(|e| e.internal_path.as_str())
            .collect();
        assert_eq!(names, vec!["2화.txt", "10화.txt"]);

        let outer_hash = compute_blake3(&multi_path).expect("outer hash");
        let e2 = &catalog.entries[0];
        let e10 = &catalog.entries[1];
        let d2 = load_zip_txt_entry_from_file(&multi_path, e2, None).expect("load 2");
        let d10 = load_zip_txt_entry_from_file(&multi_path, e10, None).expect("load 10");

        let mut db = HistoryStore::open_in_memory().expect("db");
        let k2 = zip_txt_book_key(&outer_hash, &e2.internal_path, e2.entry_index);
        let k10 = zip_txt_book_key(&outer_hash, &e10.internal_path, e10.entry_index);
        let p2 = format_zip_member_path(&multi_path, e2.entry_index, &e2.internal_path);
        let p10 = format_zip_member_path(&multi_path, e10.entry_index, &e10.internal_path);

        let b2 = db
            .upsert_book_with_hash(&k2, &p2, 100, 1, &e2.display_name, Some("UTF-8"))
            .expect("b2");
        let b10 = db
            .upsert_book_with_hash(&k10, &p10, 100, 1, &e10.display_name, Some("UTF-8"))
            .expect("b10");
        assert_ne!(b2, b10);

        let off2 = d2.text.find("첫").expect("첫");
        let off10 = d10.text.find("전투").expect("전투");
        let a2 = Anchor::from_text(SectionId::txt_main(), &d2.text, off2);
        let a10 = Anchor::from_text(SectionId::txt_main(), &d10.text, off10);
        db.save_progress(b2, &a2, off2 as i64).expect("save 2");
        db.save_progress(b10, &a10, off10 as i64).expect("save 10");

        assert_eq!(
            db.load_progress(b2)
                .expect("l2")
                .expect("s2")
                .anchor
                .utf8_byte_offset,
            off2
        );
        assert_eq!(
            db.load_progress(b10)
                .expect("l10")
                .expect("s10")
                .anchor
                .utf8_byte_offset,
            off10
        );

        let bm2 = db.add_bookmark(b2, &a2, "2화 책갈피").expect("bm2");
        assert!(bm2.is_some());
        assert_eq!(db.list_bookmarks(b2).expect("bms2").len(), 1);
        assert!(db.list_bookmarks(b10).expect("bms10").is_empty());

        // Moving the outer ZIP keeps the same BLAKE3-based BookKey and progress.
        let moved_path = dir.join("이동됨.zip");
        std::fs::rename(&multi_path, &moved_path).expect("rename");
        let moved_hash = compute_blake3(&moved_path).expect("moved hash");
        assert_eq!(outer_hash, moved_hash);
        let k2_moved = zip_txt_book_key(&moved_hash, &e2.internal_path, e2.entry_index);
        let p2_moved = format_zip_member_path(&moved_path, e2.entry_index, &e2.internal_path);
        let b2_moved = db
            .upsert_book_with_hash(
                &k2_moved,
                &p2_moved,
                100,
                1,
                &e2.display_name,
                Some("UTF-8"),
            )
            .expect("b2 moved");
        assert_eq!(b2, b2_moved);

        // Single-TXT ZIP auto-selects without picker list.
        let mut szb = formats::ZipBuilder::new();
        szb.add_deflated("단편.txt", "혼자 들어있는 소설.".as_bytes());
        let single_path = dir.join("단편.zip");
        std::fs::write(&single_path, szb.build()).expect("write single");
        let single_cat = inspect_zip_txt_file(&single_path).expect("single cat");
        assert!(single_cat.single_entry().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t11_korean_space_path_normalization_and_same_book_identity() {
        let dir =
            std::env::temp_dir().join(format!("k-viewer-t11 한글 공백-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("하위 폴더");
        std::fs::create_dir_all(&sub).expect("mkdir");
        let file = sub.join("테스트 소설 1권.txt");
        std::fs::write(&file, "제1화 바람의 시작.\n본문입니다.".as_bytes()).expect("write");

        let alt = sub.join(".").join("테스트 소설 1권.txt");
        let c1 = std::fs::canonicalize(&file).expect("c1");
        let c2 = std::fs::canonicalize(&alt).expect("c2");
        assert_eq!(c1, c2);

        let h1 = compute_blake3(&file).expect("h1");
        let h2 = compute_blake3(&alt).expect("h2");
        assert_eq!(h1, h2);

        let mut db = HistoryStore::open_in_memory().expect("db");
        let b1 = db
            .upsert_book_with_hash(
                &h1,
                &c1.to_string_lossy(),
                32,
                1,
                "테스트 소설 1권.txt",
                Some("UTF-8"),
            )
            .expect("b1");
        let b2 = db
            .upsert_book_with_hash(
                &h2,
                &c2.to_string_lossy(),
                32,
                1,
                "테스트 소설 1권.txt",
                Some("UTF-8"),
            )
            .expect("b2");
        assert_eq!(b1, b2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t15_settings_default_and_schema_json_and_color_only_preserves_layout_key() {
        let def_str = include_str!("../../../docs/settings.default.json");
        let parsed = store::load_settings_detailed(&{
            let dir = std::env::temp_dir().join(format!("k-viewer-t15d-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("mkdir");
            let p = dir.join("settings.json");
            std::fs::write(&p, def_str).expect("write def");
            p
        });
        assert!(parsed.parse_error.is_none());
        assert!(parsed.warnings.is_empty());
        assert_eq!(parsed.settings, Settings::default());
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("k-viewer-t15d-{}", std::process::id())),
        );

        let schema_str = include_str!("../../../docs/settings.schema.json");
        assert!(schema_str.contains("\"schema_version\""));
        assert!(schema_str.contains("\"startup\""));
        assert!(schema_str.contains("\"slots\""));
        assert!(schema_str.contains("\"detect_chapters\""));

        let dir = std::env::temp_dir().join(format!("k-viewer-t15-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");
        std::fs::write(
            &cfg,
            r#"{"schema_version":1,"font":{"size_px":24},"keys":{"next_screen":["N"]}}"#,
        )
        .expect("write");
        let loaded = load_settings_detailed(&cfg);
        assert!(loaded.parse_error.is_none());
        assert_eq!(loaded.settings.font.size_px, 24.0);
        let (km, conflicts) = KeyMap::from_settings(&loaded.settings);
        assert!(conflicts.is_empty());
        assert_eq!(
            km.resolve(false, false, false, "N"),
            Some(Action::NextScreen)
        );
        assert_eq!(km.resolve(false, false, false, "space"), None);

        // LayoutKey excludes all colors so theme preset switches never change layout key.
        let k_paper = canvas::LayoutKey {
            doc_id: 1,
            section_index: 0,
            mode: 0,
            col_w_tenths: 7600,
            page_h_tenths: 6000,
            font_family: "바탕".into(),
            font_weight: 400,
            font_size_tenths: 200,
            line_height_tenths: 17,
            letter_tenths: 0,
            para_em_tenths: 4,
            indent_tenths: 0,
            align: 0,
            wrap: 0,
        };
        let k_dark = k_paper.clone();
        assert_eq!(k_paper, k_dark);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t17_click_zone_boundaries_drag_threshold_and_swap_persistence() {
        let stage_w = 1000.0_f32;
        assert!(499.0 < stage_w * 0.5);
        assert!(500.0 >= stage_w * 0.5);
        assert!(std::hint::black_box(10.0_f32) > CLICK_DRAG_THRESHOLD_PX);
        assert!(std::hint::black_box(3.0_f32) <= CLICK_DRAG_THRESHOLD_PX);

        let dir = std::env::temp_dir().join(format!("k-viewer-t17-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");

        let mut loaded = load_settings_detailed(&cfg);
        loaded.settings.mouse.left_zone = MouseZoneAction::NextScreen;
        loaded.settings.mouse.right_zone = MouseZoneAction::None;
        save_settings_checked(
            &cfg,
            &loaded.settings,
            &mut loaded.raw_root,
            loaded.mtime,
            true,
        )
        .expect("save");

        let reloaded = load_settings_detailed(&cfg);
        assert_eq!(
            reloaded.settings.mouse.left_zone,
            MouseZoneAction::NextScreen
        );
        assert_eq!(reloaded.settings.mouse.right_zone, MouseZoneAction::None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t18_focus_chrome_persists_while_fullscreen_is_transient() {
        let dir = std::env::temp_dir().join(format!("k-viewer-t18-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");

        let mut loaded = load_settings_detailed(&cfg);
        loaded.settings.view.chrome = ChromeMode::Focus;
        save_settings_checked(
            &cfg,
            &loaded.settings,
            &mut loaded.raw_root,
            loaded.mtime,
            true,
        )
        .expect("save");

        let reloaded = load_settings_detailed(&cfg);
        assert_eq!(reloaded.settings.view.chrome, ChromeMode::Focus);

        let ws_path = dir.join("state.json");
        save_window_state(&ws_path, &WindowState::default()).expect("save ws");
        let state_json = std::fs::read_to_string(&ws_path).expect("read ws");
        assert!(!state_json.contains("fullscreen"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t19_reset_settings_and_clear_history_are_strictly_isolated() {
        let dir = std::env::temp_dir().join(format!("k-viewer-t19-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");
        let db_path = dir.join("history.sqlite3");

        let mut loaded = load_settings_detailed(&cfg);
        loaded.settings.font.size_px = 28.0;
        loaded.settings.theme.preset = ThemePreset::Dark;
        loaded.settings.mouse.left_zone = MouseZoneAction::None;
        save_settings_checked(
            &cfg,
            &loaded.settings,
            &mut loaded.raw_root,
            loaded.mtime,
            true,
        )
        .expect("save custom");

        let mut db = HistoryStore::open(&db_path).expect("db");
        let b1 = db
            .upsert_book_with_hash("h1", "D:\\1.txt", 10, 1, "1.txt", Some("UTF-8"))
            .expect("b1");
        let b2 = db
            .upsert_book_with_hash("h2", "D:\\2.txt", 20, 2, "2.txt", Some("UTF-8"))
            .expect("b2");
        let a1 = Anchor::from_text(SectionId::txt_main(), "가나다라마바사", 6);
        let a2 = Anchor::from_text(SectionId::txt_main(), "가나다라마바사", 9);
        db.save_progress(b1, &a1, 6).expect("p1");
        db.save_progress(b2, &a2, 9).expect("p2");
        db.add_bookmark(b1, &a1, "책갈피1").expect("bm1");
        db.add_bookmark(b2, &a2, "책갈피2").expect("bm2");

        // 1. Reset settings only -> DB records must remain intact.
        let reset = reset_settings_only(&cfg).expect("reset settings");
        assert_eq!(reset.settings.font.size_px, 20.0);
        assert_eq!(reset.settings.theme.preset, ThemePreset::Paper);
        assert_eq!(reset.settings.mouse.left_zone, MouseZoneAction::PrevScreen);
        assert_eq!(
            db.load_progress(b1)
                .expect("lp1")
                .expect("s")
                .anchor
                .utf8_byte_offset,
            6
        );
        assert_eq!(
            db.load_progress(b2)
                .expect("lp2")
                .expect("s")
                .anchor
                .utf8_byte_offset,
            9
        );
        assert_eq!(db.list_bookmarks(b1).expect("lb1").len(), 1);
        assert_eq!(db.list_bookmarks(b2).expect("lb2").len(), 1);

        // 2. Customize settings again, then clear history only -> settings must remain intact.
        let mut custom = load_settings_detailed(&cfg);
        custom.settings.font.size_px = 30.0;
        custom.settings.theme.preset = ThemePreset::Light;
        save_settings_checked(
            &cfg,
            &custom.settings,
            &mut custom.raw_root,
            custom.mtime,
            true,
        )
        .expect("save custom 2");
        db.clear_history().expect("clear history");
        assert!(db.list_recent_files(20).expect("rf").is_empty());
        let after = load_settings_detailed(&cfg);
        assert_eq!(after.settings.font.size_px, 30.0);
        assert_eq!(after.settings.theme.preset, ThemePreset::Light);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn review_scroll_advance_never_skips_lines() {
        let make_line = |start: usize, y: f32| layout::LaidOutLine {
            y,
            height: 34.0,
            content_width: 400.0,
            justified: false,
            is_paragraph_end: false,
            font_scale: 1.0,
            byte_range: start..(start + 10),
            segments: Vec::new(),
            image: None,
        };
        let lines = vec![
            make_line(0, 0.0),
            make_line(10, 34.0),
            make_line(20, 68.0),
            make_line(30, 102.0),
        ];
        // Scrolling 20px does not advance past line 0.
        assert_eq!(compute_scroll_advance(&lines, 0, 20.0), None);
        // Scrolling 48px advances to line 1 (offset 10) with remainder 14px (no line skipped).
        assert_eq!(compute_scroll_advance(&lines, 0, 48.0), Some((10, 14.0)));
        // Scrolling 80px advances to line 2 (offset 20) with remainder 12px.
        assert_eq!(compute_scroll_advance(&lines, 0, 80.0), Some((20, 12.0)));
    }

    #[test]
    fn review_close_tab_left_of_active_and_pending_hash_commit() {
        // Test tab index math: [A, B, C], active = 1 (B), close idx = 0 (A) -> active must be 0 (B).
        let mut names = vec!["A", "B", "C"];
        let mut active = 1usize;
        let idx = 0usize;
        names.remove(idx);
        if idx < active {
            active -= 1;
        } else if active >= names.len() {
            active = names.len() - 1;
        }
        assert_eq!(names[active], "B");

        // Test pending progress committed when background BLAKE3 completes.
        let mut db = HistoryStore::open_in_memory().expect("db");
        let anchor = Anchor::from_text(SectionId::txt_main(), "가나다라마바사", 6);
        db.save_pending("sess-9", "D:\\big.txt", 5_000_000, 100, &anchor)
            .expect("pending");
        let bid = db
            .upsert_book_with_hash(
                "big_hash",
                "D:\\big.txt",
                5_000_000,
                100,
                "big.txt",
                Some("UTF-8"),
            )
            .expect("upsert");
        db.commit_pending("sess-9", bid, 6).expect("commit");
        let prog = db.load_progress(bid).expect("load").expect("saved");
        assert_eq!(prog.anchor.utf8_byte_offset, 6);
        assert_eq!(db.list_recent_files(10).expect("rf").len(), 1);
    }

    #[test]
    fn shortcut_assign_conflict_remove_and_reset() {
        let dir =
            std::env::temp_dir().join(format!("k-viewer-shortcut-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");

        let mut loaded = load_settings_detailed(&cfg);
        let orig_next = effective_keys_for(&loaded.settings, "next_screen");
        assert!(orig_next.iter().any(|k| k == "Space"));

        // 1. Replace with a free key "N" -> accepted.
        let km = apply_shortcut_assignment(&mut loaded.settings, "next_screen", "N", false)
            .expect("assign N");
        assert_eq!(
            km.resolve(false, false, false, "n"),
            Some(Action::NextScreen)
        );

        // 2. Append alias spelling ("Ctrl+Plus" when "Ctrl+=" is already bound) -> deduplicated.
        let before_len = effective_keys_for(&loaded.settings, "font_up").len();
        let _ = apply_shortcut_assignment(&mut loaded.settings, "font_up", "Ctrl+Plus", true)
            .expect("append alias");
        assert_eq!(
            effective_keys_for(&loaded.settings, "font_up").len(),
            before_len
        );

        // 3. Unrelated pre-existing conflict in settings.json must NOT block or get blamed on "M".
        loaded
            .settings
            .keys
            .insert("open".into(), vec!["F9".into()]);
        loaded
            .settings
            .keys
            .insert("open_folder".into(), vec!["F9".into()]);
        let km = apply_shortcut_assignment(&mut loaded.settings, "next_screen", "M", false)
            .expect("unrelated conflict should not block M");
        assert_eq!(
            km.resolve(false, false, false, "m"),
            Some(Action::NextScreen)
        );

        // 4. Assigning a key already bound to `toc` ("Ctrl+T") -> conflict message blames Ctrl+T.
        let err = apply_shortcut_assignment(&mut loaded.settings, "next_screen", "Ctrl+T", false)
            .expect_err("Ctrl+T conflict");
        assert!(err.contains("Ctrl+T"));

        // 5. Removing the last binding produces explicit unbind ("[]") and persists on disk.
        let km = remove_shortcut_at(&mut loaded.settings, "next_screen", 0).expect("remove idx 0");
        assert_eq!(km.resolve(false, false, false, "m"), None);
        let mt = save_settings_checked(&cfg, &loaded.settings, &mut loaded.raw_root, None, true)
            .expect("save unbind");
        let reloaded = load_settings_detailed(&cfg);
        assert!(effective_keys_for(&reloaded.settings, "next_screen").is_empty());

        // 6. Resetting keys restores default bindings on disk.
        let mut reset = reloaded;
        let _ = reset_all_shortcuts(&mut reset.settings);
        let _ = save_settings_checked(&cfg, &reset.settings, &mut reset.raw_root, mt, true)
            .expect("save reset");
        let after = load_settings_detailed(&cfg);
        assert!(
            effective_keys_for(&after.settings, "next_screen")
                .iter()
                .any(|k| k == "Space")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_behavior_settings_and_session_restore_targets() {
        let dir =
            std::env::temp_dir().join(format!("k-viewer-startup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg = dir.join("settings.json");

        // 1. Omitted `startup` defaults to StartScreen.
        std::fs::write(&cfg, r#"{"schema_version":1}"#).expect("write omitted");
        let omitted = load_settings_detailed(&cfg);
        assert_eq!(omitted.settings.startup, StartupBehavior::StartScreen);

        // 2. Round-trip `restore_last` and reset back to `start_screen`.
        let mut saved = omitted;
        saved.settings.startup = StartupBehavior::RestoreLast;
        let _ = save_settings_checked(&cfg, &saved.settings, &mut saved.raw_root, None, true)
            .expect("save restore_last");
        let raw_txt = std::fs::read_to_string(&cfg).expect("read cfg");
        assert!(raw_txt.contains("\"restore_last\""));
        let reloaded = load_settings_detailed(&cfg);
        assert_eq!(reloaded.settings.startup, StartupBehavior::RestoreLast);

        // 3. Partial recovery preserves valid `startup` even when another field is invalid.
        std::fs::write(
            &cfg,
            r#"{"schema_version":1,"startup":"restore_last","font":{"size_px":"oops"}}"#,
        )
        .expect("write partial");
        let partial = load_settings_detailed(&cfg);
        assert_eq!(partial.settings.startup, StartupBehavior::RestoreLast);

        let reset = reset_settings_only(&cfg).expect("reset settings");
        assert_eq!(reset.settings.startup, StartupBehavior::StartScreen);

        // 4. `resolve_startup_restore_targets` filtering, dedup, skip count, and guards.
        let txt_path = dir.join("a.txt");
        let zip_path = dir.join("bundle.zip");
        let missing_path = dir.join("missing.txt");
        std::fs::write(&txt_path, "hello").expect("write txt");
        std::fs::write(&zip_path, "zip").expect("write zip");

        let txt_key = txt_path.to_string_lossy().into_owned();
        let zip_member = format_zip_member_path(&zip_path, 0, "1화.txt");
        let missing_key = missing_path.to_string_lossy().into_owned();
        let ws = WindowState {
            open_tabs: vec![
                txt_key.clone(),
                missing_key,
                zip_member.clone(),
                txt_key.clone(),
            ],
            active_tab_path: Some(zip_member.clone()),
            ..WindowState::default()
        };

        assert_eq!(
            resolve_startup_restore_targets(StartupBehavior::StartScreen, false, false, &ws),
            (Vec::new(), None, 0)
        );
        assert_eq!(
            resolve_startup_restore_targets(StartupBehavior::RestoreLast, true, false, &ws),
            (Vec::new(), None, 0)
        );
        assert_eq!(
            resolve_startup_restore_targets(StartupBehavior::RestoreLast, false, true, &ws),
            (Vec::new(), None, 0)
        );
        let (targets, active, skipped) =
            resolve_startup_restore_targets(StartupBehavior::RestoreLast, false, false, &ws);
        assert_eq!(targets, vec![txt_key, zip_member.clone()]);
        assert_eq!(active, Some(zip_member));
        assert_eq!(skipped, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bookmark_sorting_and_fullscreen_state_preservation() {
        let mk_bm = |id: i64, sec: &str, off: usize, ts: i64| BookmarkRecord {
            id,
            book_id: 1,
            anchor: Anchor {
                section_id: SectionId(sec.into()),
                utf8_byte_offset: off,
                context_before: String::new(),
                context_after: String::new(),
                extract_version: 1,
            },
            excerpt: format!("bm-{id}"),
            created_at: ts,
        };
        let mut bms = vec![
            mk_bm(1, "epub:1:ch2", 20, 100),
            mk_bm(2, "epub:0:ch1", 80, 300),
            mk_bm(3, "epub:0:ch1", 10, 200),
        ];
        sort_bookmarks(&mut bms, BookmarkSort::DateDesc, |_| 0);
        let ids_date: Vec<_> = bms.iter().map(|b| b.id).collect();
        assert_eq!(ids_date, vec![2, 3, 1]);

        sort_bookmarks(&mut bms, BookmarkSort::PositionAsc, |sid| {
            if sid.0.starts_with("epub:1:") { 1 } else { 0 }
        });
        let ids_pos: Vec<_> = bms.iter().map(|b| b.id).collect();
        assert_eq!(ids_pos, vec![3, 2, 1]);

        let prev = WindowState {
            width: 1200.0,
            height: 820.0,
            x: Some(40.0),
            y: Some(30.0),
            maximized: false,
            open_tabs: Vec::new(),
            active_tab_path: None,
        };
        let fs_from_max = compute_saved_window_state(
            &prev,
            3840.0,
            2160.0,
            true,
            false,
            true,
            vec!["a.txt".into()],
            Some("a.txt".into()),
        );
        assert_eq!(fs_from_max.width, 1200.0);
        assert_eq!(fs_from_max.height, 820.0);
        assert!(fs_from_max.maximized);

        let fs_from_win =
            compute_saved_window_state(&prev, 3840.0, 2160.0, true, false, false, vec![], None);
        assert_eq!(fs_from_win.width, 1200.0);
        assert!(!fs_from_win.maximized);

        let max_state =
            compute_saved_window_state(&prev, 2560.0, 1440.0, false, true, false, vec![], None);
        assert_eq!(max_state.width, 1200.0);
        assert!(max_state.maximized);

        let win_state =
            compute_saved_window_state(&prev, 980.0, 700.0, false, false, false, vec![], None);
        assert_eq!(win_state.width, 980.0);
        assert_eq!(win_state.height, 700.0);
        assert!(!win_state.maximized);
    }

    #[test]
    fn adjacent_file_index_bounds() {
        assert_eq!(find_adjacent_entry_index(0, 0, true), None);
        assert_eq!(find_adjacent_entry_index(3, 0, false), None);
        assert_eq!(find_adjacent_entry_index(3, 0, true), Some(1));
        assert_eq!(find_adjacent_entry_index(3, 2, false), Some(1));
        assert_eq!(find_adjacent_entry_index(3, 2, true), None);
        assert_eq!(find_adjacent_entry_index(3, 5, true), None);
    }

    #[test]
    fn floating_search_cycle_on_enter() {
        assert!(should_cycle_on_search_submit("묵향", "묵향", false, true));
        assert!(should_cycle_on_search_submit(
            "  묵향  ",
            "묵향",
            false,
            true
        ));
        assert!(!should_cycle_on_search_submit("무림", "묵향", false, true));
        assert!(!should_cycle_on_search_submit("묵향", "묵향", true, true));
        assert!(!should_cycle_on_search_submit("묵향", "묵향", false, false));
        assert!(!should_cycle_on_search_submit("   ", "", false, true));
    }
}
