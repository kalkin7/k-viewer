//! Core domain models for k-viewer. Strictly independent of GPUI and OS APIs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_EXTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SectionId(pub String);

impl SectionId {
    pub fn txt_main() -> Self {
        Self("txt:0".to_string())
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSettings {
    pub collapse_blank_lines: bool,
    pub join_wrapped_lines: bool,
    pub detect_chapters: bool,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            collapse_blank_lines: false,
            join_wrapped_lines: false,
            detect_chapters: true,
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
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub view: ViewSettings,
    pub font: FontSettings,
    pub theme: ThemeSettings,
    pub text: TextSettings,
    pub mouse: MouseSettings,
    pub keys: BTreeMap<String, Vec<String>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            view: ViewSettings::default(),
            font: FontSettings::default(),
            theme: ThemeSettings::default(),
            text: TextSettings::default(),
            mouse: MouseSettings::default(),
            keys: default_keybindings(),
        }
    }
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
        ("next_bookmark", &["F2"]),
        ("prev_bookmark", &["Shift+F2"]),
        ("font_up", &["Ctrl+Plus"]),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_uses_utf8_byte_offsets_for_hangul() {
        let text = "가나다";
        let anchor = Anchor::from_text(SectionId::txt_main(), text, 6);
        assert_eq!(anchor.utf8_byte_offset, 6);
        assert_eq!(anchor.context_before, "가나");
        assert_eq!(anchor.context_after, "다");
        assert_eq!(&text[anchor.utf8_byte_offset..], "다");
    }

    #[test]
    fn anchor_clamps_non_boundary_byte_offset() {
        let text = "가나다";
        let anchor = Anchor::from_text(SectionId::txt_main(), text, 5);
        assert_eq!(anchor.utf8_byte_offset, 3);
        assert_eq!(anchor.context_after, "나다");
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
    fn hex_color_parser() {
        assert_eq!(parse_hex_color("#F2EDDF"), Some((0xF2, 0xED, 0xDF)));
        assert_eq!(parse_hex_color("262626"), Some((0x26, 0x26, 0x26)));
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#GGGGGG"), None);
    }
}
