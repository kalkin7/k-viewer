//! Core domain models for k-viewer. Strictly independent of GPUI and OS APIs.

pub mod chapters;
pub mod search;
pub mod text_cleanup;

pub use chapters::{
    TxtChapter, current_txt_chapter_index, detect_txt_chapters, is_txt_chapter_heading,
    next_txt_chapter_offset, prev_txt_chapter_offset, txt_toc_entries,
};
pub use search::{SearchHit, SearchSectionInput, search_section_chunked, search_sections};
pub use text_cleanup::{CleanedTextView, TextSpanMap, build_cleaned_text};

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_EXTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SectionId(pub String);

impl SectionId {
    pub fn txt_main() -> Self {
        Self("txt:0".to_string())
    }

    pub fn epub_spine(spine_index: usize, normalized_path: &str) -> Self {
        Self(format!("epub:{spine_index}:{normalized_path}"))
    }
}

/// Semantic block category extracted from XHTML (R04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    Quote,
    ListItem,
    Preformatted,
    Caption,
    Image,
    HorizontalRule,
}

/// Limited publisher alignment hint; `Inherit` follows the user's Left/Justify choice (R02c / R04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlockAlignHint {
    #[default]
    Inherit,
    Left,
    Center,
    Right,
}

/// Block-level layout annotation referencing a UTF-8 byte range in `RichSection::text`.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockAnnotation {
    pub byte_range: Range<usize>,
    pub kind: BlockKind,
    pub align_hint: BlockAlignHint,
    pub extra_indent_em: f32,
    pub font_scale: f32,
    pub is_bold: bool,
    pub is_muted: bool,
}

/// Inline formatting span referencing a UTF-8 byte range in `RichSection::text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub byte_range: Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub code: bool,
    pub superscript: bool,
    pub link_index: Option<usize>,
}

/// Resolved internal link target inside an EPUB book (external URLs are never stored here).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkTarget {
    pub target_path: String,
    pub fragment: Option<String>,
    pub is_footnote: bool,
}

/// Embedded image entry anchored to a single `U+FFFC` character in `RichSection::text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionImage {
    pub utf8_byte_offset: usize,
    pub resource_path: Option<String>,
    pub alt: String,
    pub blocked_external: bool,
}

/// Table-of-contents entry from EPUB 3 `nav`, EPUB 2 NCX, or fallback headings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocItem {
    pub title: String,
    pub target_path: String,
    pub fragment: Option<String>,
    pub level: u8,
}

/// Normalized EPUB spine section keeping block/inline structure, links, images, and `#id` anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct RichSection {
    pub id: SectionId,
    pub spine_index: usize,
    pub internal_path: String,
    pub title: String,
    pub linear: bool,
    pub text: String,
    pub hard_break_offsets: Vec<usize>,
    pub blocks: Vec<BlockAnnotation>,
    pub inline_spans: Vec<InlineSpan>,
    pub links: Vec<LinkTarget>,
    pub images: Vec<SectionImage>,
    pub id_offsets: BTreeMap<String, usize>,
}

/// Maximum per-book navigation/footnote back history entries (R04).
pub const MAX_NAV_HISTORY: usize = 50;

/// Per-book back-navigation stack for internal links and footnote round-trips (Alt+Left).
#[derive(Debug, Clone, Default)]
pub struct NavHistory {
    entries: VecDeque<Anchor>,
}

impl NavHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, anchor: Anchor) {
        if self.entries.back() == Some(&anchor) {
            return;
        }
        while self.entries.len() >= MAX_NAV_HISTORY {
            self.entries.pop_front();
        }
        self.entries.push_back(anchor);
    }

    pub fn pop(&mut self) -> Option<Anchor> {
        self.entries.pop_back()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Generation guard preventing stale async search/load results from polluting the active view (T07).
#[derive(Debug, Clone)]
pub struct AsyncGenerationGuard {
    session_id: Arc<AtomicU64>,
    query_id: Arc<AtomicU64>,
}

impl Default for AsyncGenerationGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncGenerationGuard {
    pub fn new() -> Self {
        Self {
            session_id: Arc::new(AtomicU64::new(1)),
            query_id: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Advance session ID and implicitly cancel any active search query.
    pub fn next_session(&self) -> u64 {
        self.query_id.fetch_add(1, AtomicOrdering::Release);
        self.session_id.fetch_add(1, AtomicOrdering::Release) + 1
    }

    pub fn current_session(&self) -> u64 {
        self.session_id.load(AtomicOrdering::Acquire)
    }

    /// Start a new search query bound to the current session.
    pub fn next_query(&self) -> (u64, u64) {
        let s = self.session_id.load(AtomicOrdering::Acquire);
        let q = self.query_id.fetch_add(1, AtomicOrdering::Release) + 1;
        (s, q)
    }

    pub fn cancel_query(&self) {
        self.query_id.fetch_add(1, AtomicOrdering::Release);
    }

    pub fn is_search_current(&self, expected_session: u64, expected_query: u64) -> bool {
        self.session_id.load(AtomicOrdering::Acquire) == expected_session
            && self.query_id.load(AtomicOrdering::Acquire) == expected_query
    }

    pub fn make_cancel_fn(
        &self,
        expected_session: u64,
        expected_query: u64,
    ) -> impl Fn() -> bool + Send + Sync + 'static {
        let s = Arc::clone(&self.session_id);
        let q = Arc::clone(&self.query_id);
        move || {
            s.load(AtomicOrdering::Acquire) != expected_session
                || q.load(AtomicOrdering::Acquire) != expected_query
        }
    }
}

/// Source-stable reading anchor based on UTF-8 byte offsets of the normalized base string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub section_id: SectionId,
    pub utf8_byte_offset: usize,
    pub context_before: String,
    pub context_after: String,
    pub extract_version: u32,
}

impl Anchor {
    /// Creates an anchor pointing to `utf8_byte_offset` in `base_text`.
    /// Clamps to a valid UTF-8 character boundary if needed.
    pub fn from_text(section_id: SectionId, base_text: &str, byte_offset: usize) -> Self {
        let mut offset = byte_offset.min(base_text.len());
        while offset > 0 && !base_text.is_char_boundary(offset) {
            offset -= 1;
        }
        let before: String = base_text[..offset]
            .chars()
            .rev()
            .take(16)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let after: String = base_text[offset..].chars().take(16).collect();
        Self {
            section_id,
            utf8_byte_offset: offset,
            context_before: before,
            context_after: after,
            extract_version: DEFAULT_EXTRACT_VERSION,
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

/// Resolve a stored `Anchor` against `text`.
/// Returns `(byte_offset, recovered)` where `recovered` is true when fallback context search or
/// reset to 0 was needed.
pub fn resolve_anchor_in_text(text: &str, anchor: &Anchor) -> (usize, bool) {
    if text.is_empty() {
        return (0, false);
    }
    let off = anchor.utf8_byte_offset;
    if off <= text.len() && text.is_char_boundary(off) {
        let after_ok =
            anchor.context_after.is_empty() || text[off..].starts_with(&anchor.context_after);
        let before_ok =
            anchor.context_before.is_empty() || text[..off].ends_with(&anchor.context_before);
        if after_ok && before_ok {
            return (off, false);
        }
    }

    let combined = format!("{}{}", anchor.context_before, anchor.context_after);
    if !combined.is_empty() {
        let mut iter = text.match_indices(&combined);
        if let Some((pos, _)) = iter.next()
            && iter.next().is_none()
        {
            let target = (pos + anchor.context_before.len()).min(text.len());
            if text.is_char_boundary(target) {
                return (target, true);
            }
        }
    }

    if !anchor.context_after.is_empty() {
        let mut iter = text.match_indices(&anchor.context_after);
        if let Some((pos, _)) = iter.next()
            && iter.next().is_none()
        {
            return (pos, true);
        }
    }

    (0, true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Single,
    Spread,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChromeMode {
    #[default]
    Normal,
    Focus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlignment {
    #[default]
    Left,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WrapPolicy {
    #[default]
    Word,
    Grapheme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseZoneAction {
    PrevScreen,
    NextScreen,
    ToggleTools,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreset {
    Light,
    #[default]
    Paper,
    Dark,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeColors {
    pub background: String,
    pub text: String,
    pub heading: String,
    pub muted: String,
    pub link: String,
    #[serde(alias = "match")]
    pub match_bg: String,
    pub active_match: String,
    pub match_text: String,
}

impl ThemeColors {
    pub fn paper() -> Self {
        Self {
            background: "#F2EDDF".into(),
            text: "#413B30".into(),
            heading: "#312921".into(),
            muted: "#645D52".into(),
            link: "#28597A".into(),
            match_bg: "#EADBA3".into(),
            active_match: "#F3BE58".into(),
            match_text: "#201C16".into(),
        }
    }

    pub fn light() -> Self {
        Self {
            background: "#FAFAFA".into(),
            text: "#262626".into(),
            heading: "#141414".into(),
            muted: "#5D636A".into(),
            link: "#1D5B8C".into(),
            match_bg: "#F4E3A1".into(),
            active_match: "#F2B84B".into(),
            match_text: "#1A1A1A".into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            background: "#202225".into(),
            text: "#CDD0D3".into(),
            heading: "#ECEFF2".into(),
            muted: "#949BA4".into(),
            link: "#7CB8E8".into(),
            match_bg: "#5B4D25".into(),
            active_match: "#8E6A1C".into(),
            match_text: "#F5F6F8".into(),
        }
    }

    pub fn for_preset(preset: ThemePreset, custom: &ThemeColors) -> Self {
        match preset {
            ThemePreset::Paper => Self::paper(),
            ThemePreset::Light => Self::light(),
            ThemePreset::Dark => Self::dark(),
            ThemePreset::Custom => custom.clone(),
        }
    }
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self::paper()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewSettings {
    pub mode: ViewMode,
    pub chrome: ChromeMode,
    pub alignment: TextAlignment,
    pub max_column_px: f32,
    pub gap_px: f32,
    /// `[top, right, bottom, left]` in logical px.
    pub margin_px: [f32; 4],
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            mode: ViewMode::Single,
            chrome: ChromeMode::Normal,
            alignment: TextAlignment::Left,
            max_column_px: 760.0,
            gap_px: 40.0,
            margin_px: [32.0, 36.0, 32.0, 36.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    pub family: String,
    pub weight: u16,
    pub size_px: f32,
    pub line_height: f32,
    pub letter_px: f32,
    pub paragraph_em: f32,
    pub indent_em: f32,
    pub wrap: WrapPolicy,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: "바탕".into(),
            weight: 400,
            size_px: 20.0,
            line_height: 1.7,
            letter_px: 0.0,
            paragraph_em: 0.4,
            indent_em: 0.0,
            wrap: WrapPolicy::Word,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThemeSettings {
    pub preset: ThemePreset,
    pub custom: ThemeColors,
}

impl ThemeSettings {
    pub fn active_colors(&self) -> ThemeColors {
        ThemeColors::for_preset(self.preset, &self.custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveKind {
    Zip,
    SevenZ,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkSort {
    #[default]
    DateDesc,
    PositionAsc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSettings {
    pub collapse_blank_lines: bool,
    pub join_wrapped_lines: bool,
    pub detect_chapters: bool,
    pub next_file_at_end: bool,
    pub search_history: bool,
    pub bookmark_sort: BookmarkSort,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            collapse_blank_lines: false,
            join_wrapped_lines: false,
            detect_chapters: true,
            next_file_at_end: false,
            search_history: true,
            bookmark_sort: BookmarkSort::DateDesc,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    pub left_zone: MouseZoneAction,
    pub right_zone: MouseZoneAction,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            left_zone: MouseZoneAction::PrevScreen,
            right_zone: MouseZoneAction::NextScreen,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsSlot {
    pub name: String,
    pub view: ViewSettings,
    pub font: FontSettings,
    pub theme: ThemeSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StartupBehavior {
    #[default]
    StartScreen,
    RestoreLast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub startup: StartupBehavior,
    pub view: ViewSettings,
    pub font: FontSettings,
    pub theme: ThemeSettings,
    pub text: TextSettings,
    pub mouse: MouseSettings,
    pub keys: BTreeMap<String, Vec<String>>,
    pub slots: BTreeMap<String, SettingsSlot>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            startup: StartupBehavior::default(),
            view: ViewSettings::default(),
            font: FontSettings::default(),
            theme: ThemeSettings::default(),
            text: TextSettings::default(),
            mouse: MouseSettings::default(),
            keys: default_keybindings(),
            slots: BTreeMap::new(),
        }
    }
}

/// Separate window/session state stored in `state.json` (never mixed with `settings.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
    pub open_tabs: Vec<String>,
    pub active_tab_path: Option<String>,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1180.0,
            height: 840.0,
            x: None,
            y: None,
            maximized: false,
            open_tabs: Vec::new(),
            active_tab_path: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMeta {
    pub id: &'static str,
    pub category: &'static str,
    pub label: &'static str,
}

/// Ordered metadata for all 37 user-bindable commands (R02 / R07).
pub const ALL_COMMANDS: &[CommandMeta] = &[
    // 파일·탭
    CommandMeta {
        id: "open",
        category: "파일·탭",
        label: "파일 열기",
    },
    CommandMeta {
        id: "open_folder",
        category: "파일·탭",
        label: "폴더 열기",
    },
    CommandMeta {
        id: "recent",
        category: "파일·탭",
        label: "최근 파일·폴더",
    },
    CommandMeta {
        id: "copy",
        category: "파일·탭",
        label: "선택 본문 복사",
    },
    CommandMeta {
        id: "close_tab",
        category: "파일·탭",
        label: "현재 탭 닫기",
    },
    CommandMeta {
        id: "next_tab",
        category: "파일·탭",
        label: "다음 탭",
    },
    CommandMeta {
        id: "prev_tab",
        category: "파일·탭",
        label: "이전 탭",
    },
    // 이동
    CommandMeta {
        id: "prev_screen",
        category: "이동",
        label: "이전 화면",
    },
    CommandMeta {
        id: "next_screen",
        category: "이동",
        label: "다음 화면",
    },
    CommandMeta {
        id: "up",
        category: "이동",
        label: "위로 이동",
    },
    CommandMeta {
        id: "down",
        category: "이동",
        label: "아래로 이동",
    },
    CommandMeta {
        id: "home",
        category: "이동",
        label: "책의 처음",
    },
    CommandMeta {
        id: "end",
        category: "이동",
        label: "책의 끝",
    },
    CommandMeta {
        id: "prev_chapter",
        category: "이동",
        label: "이전 회차·장",
    },
    CommandMeta {
        id: "next_chapter",
        category: "이동",
        label: "다음 회차·장",
    },
    CommandMeta {
        id: "prev_file",
        category: "이동",
        label: "이전 파일 열기",
    },
    CommandMeta {
        id: "next_file",
        category: "이동",
        label: "다음 파일 열기",
    },
    CommandMeta {
        id: "goto",
        category: "이동",
        label: "위치/줄 이동",
    },
    CommandMeta {
        id: "next_bookmark",
        category: "이동",
        label: "다음 책갈피",
    },
    CommandMeta {
        id: "prev_bookmark",
        category: "이동",
        label: "이전 책갈피",
    },
    CommandMeta {
        id: "back",
        category: "이동",
        label: "이전 위치 복귀",
    },
    // 보기·서체
    CommandMeta {
        id: "single",
        category: "보기·서체",
        label: "한 쪽 보기",
    },
    CommandMeta {
        id: "spread",
        category: "보기·서체",
        label: "두 쪽 보기",
    },
    CommandMeta {
        id: "scroll",
        category: "보기·서체",
        label: "연속 스크롤",
    },
    CommandMeta {
        id: "font_up",
        category: "보기·서체",
        label: "글자 크기 증가",
    },
    CommandMeta {
        id: "font_down",
        category: "보기·서체",
        label: "글자 크기 감소",
    },
    CommandMeta {
        id: "font_reset",
        category: "보기·서체",
        label: "글자 크기 기본값",
    },
    // 도구
    CommandMeta {
        id: "find",
        category: "도구",
        label: "본문 검색",
    },
    CommandMeta {
        id: "find_next",
        category: "도구",
        label: "다음 검색 일치",
    },
    CommandMeta {
        id: "find_prev",
        category: "도구",
        label: "이전 검색 일치",
    },
    CommandMeta {
        id: "bookmark",
        category: "도구",
        label: "책갈피 전환",
    },
    CommandMeta {
        id: "toc",
        category: "도구",
        label: "목차 패널",
    },
    CommandMeta {
        id: "settings",
        category: "도구",
        label: "환경 설정",
    },
    CommandMeta {
        id: "toggle_focus",
        category: "도구",
        label: "집중 모드 전환",
    },
    CommandMeta {
        id: "toggle_tools",
        category: "도구",
        label: "집중 모드 도구 고정",
    },
    CommandMeta {
        id: "fullscreen",
        category: "도구",
        label: "전체 화면 전환",
    },
    CommandMeta {
        id: "cancel",
        category: "도구",
        label: "닫기 / 취소",
    },
];

pub fn command_label(id: &str) -> &str {
    ALL_COMMANDS
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.label)
        .unwrap_or(id)
}

/// Return active binding strings for `cmd_id`, inheriting defaults when omitted.
pub fn effective_keys_for(settings: &Settings, cmd_id: &str) -> Vec<String> {
    if let Some(list) = settings.keys.get(cmd_id) {
        return list.clone();
    }
    default_keybindings().remove(cmd_id).unwrap_or_default()
}

/// Format a captured keystroke into canonical `Ctrl+Shift+Alt+<Key>` form.
/// Returns `None` for bare modifier keys or empty inputs.
pub fn format_keystroke_spec(ctrl: bool, shift: bool, alt: bool, key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let norm = if key == " " {
        "space".to_string()
    } else {
        let raw = key.trim();
        if raw.is_empty() {
            return None;
        }
        KeyCombo::normalize_key_name(raw)
    };
    if matches!(
        norm.as_str(),
        "control"
            | "ctrl"
            | "shift"
            | "alt"
            | "meta"
            | "super"
            | "win"
            | "capslock"
            | "numlock"
            | "scrolllock"
    ) {
        return None;
    }
    let pretty_key = match norm.as_str() {
        "+" => "Plus".to_string(),
        "-" => "Minus".to_string(),
        "," => "Comma".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "space" => "Space".to_string(),
        "tab" => "Tab".to_string(),
        "escape" => "Escape".to_string(),
        "enter" => "Enter".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Delete".to_string(),
        other
            if other.starts_with('f')
                && other.len() <= 3
                && other[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            other.to_ascii_uppercase()
        }
        other if other.len() == 1 && other.is_ascii() => other.to_ascii_uppercase(),
        other => other.to_string(),
    };
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if shift {
        parts.push("Shift");
    }
    if alt {
        parts.push("Alt");
    }
    parts.push(&pretty_key);
    Some(parts.join("+"))
}

/// Canonical command IDs and default bindings (R02 / R07).
pub fn default_keybindings() -> BTreeMap<String, Vec<String>> {
    let entries: &[(&str, &[&str])] = &[
        ("open", &["Ctrl+O"]),
        ("open_folder", &["Ctrl+Shift+O"]),
        ("recent", &["Ctrl+R"]),
        ("copy", &["Ctrl+C"]),
        ("close_tab", &["Ctrl+W"]),
        ("next_tab", &["Ctrl+Tab"]),
        ("prev_tab", &["Ctrl+Shift+Tab"]),
        ("prev_screen", &["Left", "PageUp", "Shift+Space"]),
        ("next_screen", &["Right", "PageDown", "Space"]),
        ("up", &["Up"]),
        ("down", &["Down"]),
        ("home", &["Ctrl+Home"]),
        ("end", &["Ctrl+End"]),
        ("prev_chapter", &["Ctrl+PageUp"]),
        ("next_chapter", &["Ctrl+PageDown"]),
        ("prev_file", &["Alt+PageUp"]),
        ("next_file", &["Alt+PageDown"]),
        ("goto", &["Ctrl+G"]),
        ("next_bookmark", &["F2"]),
        ("prev_bookmark", &["Shift+F2"]),
        ("font_up", &["Ctrl+Plus", "Ctrl+="]),
        ("font_down", &["Ctrl+Minus"]),
        ("font_reset", &["Ctrl+0"]),
        ("single", &["1"]),
        ("spread", &["2"]),
        ("scroll", &["3"]),
        ("find", &["Ctrl+F"]),
        ("find_next", &["F3"]),
        ("find_prev", &["Shift+F3"]),
        ("bookmark", &["Ctrl+B"]),
        ("toc", &["Ctrl+T"]),
        ("settings", &["Ctrl+Comma"]),
        ("toggle_focus", &["F10"]),
        ("toggle_tools", &[]),
        ("back", &["Alt+Left"]),
        ("fullscreen", &["F11"]),
        ("cancel", &["Escape"]),
    ];
    entries
        .iter()
        .map(|(k, v)| {
            (
                (*k).to_string(),
                v.iter().map(|s| (*s).to_string()).collect(),
            )
        })
        .collect()
}

/// Stable action identifiers shared by buttons, keyboard, and mouse handlers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Open,
    OpenFolder,
    Recent,
    Copy,
    CloseTab,
    NextTab,
    PrevTab,
    PrevScreen,
    NextScreen,
    Up,
    Down,
    Home,
    End,
    PrevChapter,
    NextChapter,
    PrevFile,
    NextFile,
    Goto,
    NextBookmark,
    PrevBookmark,
    FontUp,
    FontDown,
    FontReset,
    ModeSingle,
    ModeSpread,
    ModeScroll,
    Find,
    FindNext,
    FindPrev,
    ToggleBookmark,
    ToggleToc,
    ToggleSettings,
    ToggleFocus,
    ToggleTools,
    Back,
    ToggleFullscreen,
    Cancel,
}

impl Action {
    pub fn from_command_id(id: &str) -> Option<Self> {
        Some(match id {
            "open" => Self::Open,
            "open_folder" => Self::OpenFolder,
            "recent" => Self::Recent,
            "copy" => Self::Copy,
            "close_tab" => Self::CloseTab,
            "next_tab" => Self::NextTab,
            "prev_tab" => Self::PrevTab,
            "prev_screen" => Self::PrevScreen,
            "next_screen" => Self::NextScreen,
            "up" => Self::Up,
            "down" => Self::Down,
            "home" => Self::Home,
            "end" => Self::End,
            "prev_chapter" => Self::PrevChapter,
            "next_chapter" => Self::NextChapter,
            "prev_file" => Self::PrevFile,
            "next_file" => Self::NextFile,
            "goto" => Self::Goto,
            "next_bookmark" => Self::NextBookmark,
            "prev_bookmark" => Self::PrevBookmark,
            "font_up" => Self::FontUp,
            "font_down" => Self::FontDown,
            "font_reset" => Self::FontReset,
            "single" => Self::ModeSingle,
            "spread" => Self::ModeSpread,
            "scroll" => Self::ModeScroll,
            "find" => Self::Find,
            "find_next" => Self::FindNext,
            "find_prev" => Self::FindPrev,
            "bookmark" => Self::ToggleBookmark,
            "toc" => Self::ToggleToc,
            "settings" => Self::ToggleSettings,
            "toggle_focus" => Self::ToggleFocus,
            "toggle_tools" => Self::ToggleTools,
            "back" => Self::Back,
            "fullscreen" => Self::ToggleFullscreen,
            "cancel" => Self::Cancel,
            _ => return None,
        })
    }
}

/// Normalized key combination (`ctrl`, `shift`, `alt`, lowercase canonical key name).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl KeyCombo {
    pub fn normalize_key_name(raw: &str) -> String {
        if raw == " " {
            return "space".to_string();
        }
        match raw.trim().to_ascii_lowercase().as_str() {
            "plus" | "=" | "equal" => "+".to_string(),
            "minus" | "-" => "-".to_string(),
            "comma" | "," => ",".to_string(),
            "esc" | "escape" => "escape".to_string(),
            "arrowleft" | "left" => "left".to_string(),
            "arrowright" | "right" => "right".to_string(),
            "arrowup" | "up" => "up".to_string(),
            "arrowdown" | "down" => "down".to_string(),
            " " | "space" | "spacebar" => "space".to_string(),
            "pgup" | "pageup" => "pageup".to_string(),
            "pgdn" | "pagedown" => "pagedown".to_string(),
            other => other.to_string(),
        }
    }

    pub fn parse(spec: &str) -> Option<Self> {
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = None;
        for part in spec.split('+') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                // Handle literal "+" like "Ctrl++"
                key = Some("+".to_string());
                continue;
            }
            match trimmed.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                _ => key = Some(Self::normalize_key_name(trimmed)),
            }
        }
        Some(Self {
            ctrl,
            shift,
            alt,
            key: key?,
        })
    }

    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        parts.push(&self.key);
        parts.join("+")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyConflict {
    pub combo: String,
    pub first_command: String,
    pub second_command: String,
}

#[derive(Debug, Clone, Default)]
pub struct KeyMap {
    bindings: HashMap<KeyCombo, Action>,
}

impl KeyMap {
    pub fn from_settings(settings: &Settings) -> (Self, Vec<KeyConflict>) {
        let mut merged = default_keybindings();
        for (cmd, list) in &settings.keys {
            merged.insert(cmd.clone(), list.clone());
        }

        let mut bindings = HashMap::new();
        let mut owners: HashMap<KeyCombo, String> = HashMap::new();
        let mut conflicts = Vec::new();

        for (cmd, specs) in merged {
            let Some(action) = Action::from_command_id(&cmd) else {
                continue;
            };
            for spec in specs {
                let Some(combo) = KeyCombo::parse(&spec) else {
                    continue;
                };
                if let Some(prev_cmd) = owners.get(&combo) {
                    if prev_cmd != &cmd {
                        conflicts.push(KeyConflict {
                            combo: combo.display(),
                            first_command: prev_cmd.clone(),
                            second_command: cmd.clone(),
                        });
                    }
                    continue;
                }
                owners.insert(combo.clone(), cmd.clone());
                bindings.insert(combo, action);
            }
        }

        (Self { bindings }, conflicts)
    }

    pub fn resolve(&self, ctrl: bool, shift: bool, alt: bool, key: &str) -> Option<Action> {
        let combo = KeyCombo {
            ctrl,
            shift,
            alt,
            key: KeyCombo::normalize_key_name(key),
        };
        self.bindings.get(&combo).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSection {
    pub id: SectionId,
    pub title: String,
    pub text: String,
}

/// Parse `#RRGGBB` into `(r, g, b)`.
pub fn parse_hex_color(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some((r, g, b))
}

fn relative_luminance(rgb: (u8, u8, u8)) -> f32 {
    let conv = |c: u8| {
        let s = c as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * conv(rgb.0) + 0.7152 * conv(rgb.1) + 0.0722 * conv(rgb.2)
}

/// WCAG 2.1 contrast ratio (1.0 to 21.0). Returns 1.0 when either hex string is invalid.
pub fn wcag_contrast_ratio(hex1: &str, hex2: &str) -> f32 {
    let (Some(a), Some(b)) = (parse_hex_color(hex1), parse_hex_color(hex2)) else {
        return 1.0;
    };
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Natural sort comparison so `"2화.txt" < "10화.txt"`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();

    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut a_num = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        a_num.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut b_num = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        b_num.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let a_trim = a_num.trim_start_matches('0');
                let b_trim = b_num.trim_start_matches('0');
                let ord = a_trim
                    .len()
                    .cmp(&b_trim.len())
                    .then_with(|| a_trim.cmp(b_trim));
                if ord != Ordering::Equal {
                    return ord;
                }
                let len_ord = a_num.len().cmp(&b_num.len());
                if len_ord != Ordering::Equal {
                    return len_ord;
                }
            }
            (Some(ac), Some(bc)) => {
                let ord = ac
                    .to_ascii_lowercase()
                    .cmp(&bc.to_ascii_lowercase())
                    .then_with(|| ac.cmp(&bc));
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Build an isolated SQLite `books.hash` key for a TXT entry inside a ZIP archive (R06).
pub fn zip_txt_book_key(
    outer_zip_blake3: &str,
    normalized_internal_path: &str,
    entry_index: usize,
) -> String {
    format!("zip:{outer_zip_blake3}:{entry_index}:{normalized_internal_path}")
}

/// Build an isolated SQLite `books.hash` key for a TXT entry inside a 7z archive.
pub fn sevenz_txt_book_key(
    outer_blake3: &str,
    normalized_internal_path: &str,
    entry_index: usize,
) -> String {
    format!("7z:{outer_blake3}:{entry_index}:{normalized_internal_path}")
}

pub fn archive_txt_book_key(
    kind: ArchiveKind,
    outer_blake3: &str,
    normalized_internal_path: &str,
    entry_index: usize,
) -> String {
    match kind {
        ArchiveKind::Zip => zip_txt_book_key(outer_blake3, normalized_internal_path, entry_index),
        ArchiveKind::SevenZ => {
            sevenz_txt_book_key(outer_blake3, normalized_internal_path, entry_index)
        }
    }
}

/// Format a virtual path string representing a TXT member inside a ZIP archive.
pub fn format_zip_member_path(
    zip_path: &std::path::Path,
    entry_index: usize,
    internal_path: &str,
) -> String {
    format!(
        "{}|zip|{entry_index}|{internal_path}",
        zip_path.to_string_lossy()
    )
}

/// Format a virtual path string representing a TXT member inside a 7z archive.
pub fn format_7z_member_path(
    archive_path: &std::path::Path,
    entry_index: usize,
    internal_path: &str,
) -> String {
    format!(
        "{}|7z|{entry_index}|{internal_path}",
        archive_path.to_string_lossy()
    )
}

pub fn format_archive_member_path(
    kind: ArchiveKind,
    archive_path: &std::path::Path,
    entry_index: usize,
    internal_path: &str,
) -> String {
    match kind {
        ArchiveKind::Zip => format_zip_member_path(archive_path, entry_index, internal_path),
        ArchiveKind::SevenZ => format_7z_member_path(archive_path, entry_index, internal_path),
    }
}

/// Parse a virtual ZIP member path created by `format_zip_member_path`.
pub fn parse_zip_member_path(raw: &str) -> Option<(std::path::PathBuf, usize, String)> {
    let (zip_part, rest) = raw.split_once("|zip|")?;
    let (idx_str, internal_path) = rest.split_once('|')?;
    let entry_index = idx_str.parse::<usize>().ok()?;
    if zip_part.is_empty() || internal_path.is_empty() {
        return None;
    }
    Some((
        std::path::PathBuf::from(zip_part),
        entry_index,
        internal_path.to_string(),
    ))
}

/// Parse a virtual 7z member path created by `format_7z_member_path`.
pub fn parse_7z_member_path(raw: &str) -> Option<(std::path::PathBuf, usize, String)> {
    let (archive_part, rest) = raw.split_once("|7z|")?;
    let (idx_str, internal_path) = rest.split_once('|')?;
    let entry_index = idx_str.parse::<usize>().ok()?;
    if archive_part.is_empty() || internal_path.is_empty() {
        return None;
    }
    Some((
        std::path::PathBuf::from(archive_part),
        entry_index,
        internal_path.to_string(),
    ))
}

/// Parse either a `|zip|` or `|7z|` virtual archive member path.
pub fn parse_archive_member_path(
    raw: &str,
) -> Option<(ArchiveKind, std::path::PathBuf, usize, String)> {
    if let Some((p, idx, inner)) = parse_zip_member_path(raw) {
        return Some((ArchiveKind::Zip, p, idx, inner));
    }
    if let Some((p, idx, inner)) = parse_7z_member_path(raw) {
        return Some((ArchiveKind::SevenZ, p, idx, inner));
    }
    None
}

/// Parsed target from `Ctrl+G` jump input (`1200`, `1200줄`, `L1200`, `#1200`, `45%`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GotoTarget {
    Percent(f32),
    Line(usize),
}

pub fn parse_goto_input(input: &str) -> Option<GotoTarget> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(num_str) = trimmed
        .strip_suffix('%')
        .or_else(|| trimmed.strip_suffix('％'))
    {
        let val = num_str.trim().parse::<f32>().ok()?;
        if !val.is_finite() {
            return None;
        }
        return Some(GotoTarget::Percent(val.clamp(0.0, 100.0)));
    }
    let cleaned = trimmed
        .strip_prefix('L')
        .or_else(|| trimmed.strip_prefix('l'))
        .or_else(|| trimmed.strip_prefix('#'))
        .unwrap_or(trimmed);
    let cleaned = cleaned.strip_suffix("줄").unwrap_or(cleaned).trim();
    let line = cleaned.parse::<usize>().ok()?;
    Some(GotoTarget::Line(line.max(1)))
}

/// Convert a 1-based line number into the UTF-8 byte offset of that line's start.
/// If `one_based_line` exceeds the total line count, returns the start of the last line.
pub fn line_number_to_byte_offset(text: &str, one_based_line: usize) -> usize {
    if one_based_line <= 1 || text.is_empty() {
        return 0;
    }
    let target_newlines = one_based_line - 1;
    let mut seen = 0usize;
    let mut last_line_start = 0usize;
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            seen += 1;
            let next = (idx + 1).min(text.len());
            if next < text.len() {
                last_line_start = next;
            }
            if seen == target_newlines {
                return next;
            }
        }
    }
    last_line_start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goto_parse_line_lookup_and_archive_member_paths() {
        assert_eq!(parse_goto_input("45%"), Some(GotoTarget::Percent(45.0)));
        assert_eq!(parse_goto_input("150％"), Some(GotoTarget::Percent(100.0)));
        assert_eq!(parse_goto_input("-5%"), Some(GotoTarget::Percent(0.0)));
        assert_eq!(parse_goto_input("1200"), Some(GotoTarget::Line(1200)));
        assert_eq!(parse_goto_input("12줄"), Some(GotoTarget::Line(12)));
        assert_eq!(parse_goto_input("L3"), Some(GotoTarget::Line(3)));
        assert_eq!(parse_goto_input("#0"), Some(GotoTarget::Line(1)));
        assert_eq!(parse_goto_input("   "), None);
        assert_eq!(parse_goto_input("NaN%"), None);

        let sample = "첫째 줄\n둘째 줄\n셋째 줄";
        assert_eq!(line_number_to_byte_offset(sample, 1), 0);
        let l2 = sample.find("둘째").expect("l2");
        let l3 = sample.find("셋째").expect("l3");
        assert_eq!(line_number_to_byte_offset(sample, 2), l2);
        assert_eq!(line_number_to_byte_offset(sample, 3), l3);
        assert_eq!(line_number_to_byte_offset(sample, 99), l3);

        let p = std::path::Path::new("D:\\novels\\book.7z");
        let v7 = format_archive_member_path(ArchiveKind::SevenZ, p, 2, "03화.txt");
        assert_eq!(
            parse_archive_member_path(&v7),
            Some((ArchiveKind::SevenZ, p.to_path_buf(), 2, "03화.txt".into()))
        );
        assert_eq!(
            archive_txt_book_key(ArchiveKind::SevenZ, "abc", "03화.txt", 2),
            "7z:abc:2:03화.txt"
        );
    }

    #[test]
    fn settings_slots_round_trip_and_default_empty() {
        let minimal = r#"{"schema_version": 1}"#;
        let parsed: Settings = serde_json::from_str(minimal).expect("minimal parse");
        assert!(parsed.slots.is_empty());

        let mut s = Settings::default();
        s.slots.insert(
            "1".into(),
            SettingsSlot {
                name: "야간 · 맑은 고딕 22px".into(),
                view: s.view.clone(),
                font: s.font.clone(),
                theme: s.theme.clone(),
            },
        );
        let json = serde_json::to_string(&s).expect("serialize");
        let back: Settings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            back.slots.get("1").expect("slot 1").name,
            "야간 · 맑은 고딕 22px"
        );
    }

    #[test]
    fn anchor_uses_utf8_byte_offsets_for_hangul() {
        let text = "가나다";
        let anchor = Anchor::from_text(SectionId::txt_main(), text, 6);
        assert_eq!(anchor.utf8_byte_offset, 6);
        assert_eq!(anchor.context_before, "가나");
        assert_eq!(anchor.context_after, "다");
        assert_eq!(&text[anchor.utf8_byte_offset..], "다");
        let json = anchor.to_json().expect("anchor json");
        let back = Anchor::from_json(&json).expect("anchor parse");
        assert_eq!(anchor, back);
    }

    #[test]
    fn anchor_clamps_non_boundary_byte_offset() {
        let text = "가나다";
        let anchor = Anchor::from_text(SectionId::txt_main(), text, 5);
        assert_eq!(anchor.utf8_byte_offset, 3);
        assert_eq!(anchor.context_after, "나다");
    }

    #[test]
    fn resolve_anchor_falls_back_to_unique_context() {
        let old = "가나다라마바사";
        let anchor = Anchor::from_text(SectionId::txt_main(), old, 6);
        let shifted = format!("머리말 {old}");
        let (off, recovered) = resolve_anchor_in_text(&shifted, &anchor);
        assert!(recovered);
        assert!(shifted[off..].starts_with("다라마"));
    }

    #[test]
    fn settings_round_trip_and_defaults() {
        let original = Settings::default();
        let json = serde_json::to_string_pretty(&original).expect("serialize settings");
        let parsed: Settings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.view.alignment, TextAlignment::Left);
        assert_eq!(parsed.font.family, "바탕");
        assert_eq!(parsed.font.size_px, 20.0);
        assert_eq!(parsed.theme.preset, ThemePreset::Paper);
        assert_eq!(parsed.keys.get("copy"), Some(&vec!["Ctrl+C".to_string()]));
        assert_eq!(
            parsed.keys.get("close_tab"),
            Some(&vec!["Ctrl+W".to_string()])
        );
    }

    #[test]
    fn hex_color_and_contrast_ratio() {
        assert_eq!(parse_hex_color("#F2EDDF"), Some((0xF2, 0xED, 0xDF)));
        assert_eq!(parse_hex_color("262626"), Some((0x26, 0x26, 0x26)));
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#GGGGGG"), None);
        assert!(wcag_contrast_ratio("#FFFFFF", "#000000") > 20.0);
        assert!(wcag_contrast_ratio("#F2EDDF", "#413B30") > 4.5);
        assert!(wcag_contrast_ratio("#CCCCCC", "#DDDDDD") < 2.0);
        assert_eq!(wcag_contrast_ratio("invalid", "#FFFFFF"), 1.0);
    }

    #[test]
    fn keymap_normalizes_and_detects_conflicts() {
        let mut s = Settings::default();
        s.keys.insert("next_screen".into(), vec!["n".into()]);
        s.keys
            .insert("prev_screen".into(), vec!["Shift+Ctrl+P".into()]);
        let (map, conflicts) = KeyMap::from_settings(&s);
        assert!(conflicts.is_empty());
        assert_eq!(
            map.resolve(false, false, false, "N"),
            Some(Action::NextScreen)
        );
        assert_eq!(
            map.resolve(true, true, false, "p"),
            Some(Action::PrevScreen)
        );

        s.keys.insert("toc".into(), vec!["N".into()]);
        let (_, conflicts) = KeyMap::from_settings(&s);
        assert_eq!(conflicts.len(), 1);
    }

    #[test]
    fn natural_sort_orders_numeric_chapters_correctly() {
        let mut items = vec!["10화.txt", "2화.txt", "1화.txt", "20화.txt"];
        items.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(items, vec!["1화.txt", "2화.txt", "10화.txt", "20화.txt"]);
    }

    #[test]
    fn epub_section_id_and_nav_history_cap() {
        let sid = SectionId::epub_spine(2, "OEBPS/ch2.xhtml");
        assert_eq!(sid.0, "epub:2:OEBPS/ch2.xhtml");

        let mut nav = NavHistory::new();
        assert!(nav.is_empty());
        for i in 0..60 {
            let a = Anchor {
                section_id: sid.clone(),
                utf8_byte_offset: i * 3,
                context_before: String::new(),
                context_after: format!("c{i}"),
                extract_version: DEFAULT_EXTRACT_VERSION,
            };
            nav.push(a.clone());
            // Duplicate consecutive push must be ignored.
            nav.push(a);
        }
        assert_eq!(nav.len(), MAX_NAV_HISTORY);
        let last = nav.pop().expect("last");
        assert_eq!(last.utf8_byte_offset, 59 * 3);
        let mut count = 1;
        while nav.pop().is_some() {
            count += 1;
        }
        assert_eq!(count, MAX_NAV_HISTORY);
        assert!(nav.is_empty());
    }

    #[test]
    fn zip_txt_book_key_and_virtual_path_round_trip() {
        let zip_path = std::path::Path::new("D:\\novels\\모음집.zip");
        let vpath = format_zip_member_path(zip_path, 3, "권1/2화.txt");
        let (parsed_zip, idx, inner) = parse_zip_member_path(&vpath).expect("parse");
        assert_eq!(parsed_zip, zip_path);
        assert_eq!(idx, 3);
        assert_eq!(inner, "권1/2화.txt");

        assert!(parse_zip_member_path("D:\\novels\\plain.txt").is_none());

        let k1 = zip_txt_book_key("abc123", "2화.txt", 0);
        let k2 = zip_txt_book_key("abc123", "10화.txt", 1);
        assert_ne!(k1, k2);
        assert_eq!(k1, "zip:abc123:0:2화.txt");
    }

    #[test]
    fn all_commands_match_default_keybindings_and_actions() {
        let defaults = default_keybindings();
        assert_eq!(ALL_COMMANDS.len(), defaults.len());
        for cmd in ALL_COMMANDS {
            assert!(
                Action::from_command_id(cmd.id).is_some(),
                "missing Action for {}",
                cmd.id
            );
            assert!(
                defaults.contains_key(cmd.id),
                "missing default binding for {}",
                cmd.id
            );
            assert!(!cmd.label.is_empty());
        }
    }

    #[test]
    fn format_keystroke_spec_round_trips_with_key_combo() {
        assert_eq!(format_keystroke_spec(true, false, false, "control"), None);
        assert_eq!(format_keystroke_spec(false, true, false, "shift"), None);
        assert_eq!(format_keystroke_spec(false, false, false, ""), None);

        let cases = [
            (true, false, false, "f", "Ctrl+F"),
            (true, true, false, "o", "Ctrl+Shift+O"),
            (false, false, true, "left", "Alt+Left"),
            (false, false, false, "pageup", "PageUp"),
            (false, true, false, "f3", "Shift+F3"),
            (true, false, false, ",", "Ctrl+Comma"),
            (true, false, false, "=", "Ctrl+Plus"),
            (true, false, false, "-", "Ctrl+Minus"),
            (false, false, false, " ", "Space"),
        ];
        for (c, s, a, k, expected) in cases {
            let spec = format_keystroke_spec(c, s, a, k).expect("spec");
            assert_eq!(spec, expected);
            let parsed = KeyCombo::parse(&spec).expect("parse");
            assert_eq!(parsed.ctrl, c);
            assert_eq!(parsed.shift, s);
            assert_eq!(parsed.alt, a);
            assert_eq!(parsed.key, KeyCombo::normalize_key_name(k));
        }
    }
}
