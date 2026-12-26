//! Embedded custom minimal SVG icon set (`AssetSource`) and theme-aware hover tooltips.

use gpui::{
    AssetSource, Context, Hsla, IntoElement, ParentElement, Render, Result, SharedString, Styled,
    Window, div, img, px, svg,
};
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    FileOpen,
    Folder,
    Recent,
    Toc,
    Search,
    Bookmark,
    SinglePage,
    SpreadPage,
    ScrollPage,
    SettingsGa,
    Focus,
    Fullscreen,
    ChevronLeft,
    ChevronRight,
    Plus,
    Close,
    WinMin,
    WinMax,
}

impl IconName {
    pub const fn path(self) -> &'static str {
        match self {
            IconName::FileOpen => "icons/file-open.svg",
            IconName::Folder => "icons/folder.svg",
            IconName::Recent => "icons/recent.svg",
            IconName::Toc => "icons/toc.svg",
            IconName::Search => "icons/search.svg",
            IconName::Bookmark => "icons/bookmark.svg",
            IconName::SinglePage => "icons/single-page.svg",
            IconName::SpreadPage => "icons/spread-page.svg",
            IconName::ScrollPage => "icons/scroll-page.svg",
            IconName::SettingsGa => "icons/settings-ga.svg",
            IconName::Focus => "icons/focus.svg",
            IconName::Fullscreen => "icons/fullscreen.svg",
            IconName::ChevronLeft => "icons/chevron-left.svg",
            IconName::ChevronRight => "icons/chevron-right.svg",
            IconName::Plus => "icons/plus.svg",
            IconName::Close => "icons/close.svg",
            IconName::WinMin => "icons/win-min.svg",
            IconName::WinMax => "icons/win-max.svg",
        }
    }
}

pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/k-viewer.png" => Some(include_bytes!("../assets/icons/k-viewer.png")),
            "icons/logo.svg" => Some(include_bytes!("../assets/icons/logo.svg")),
            "icons/file-open.svg" => Some(include_bytes!("../assets/icons/file-open.svg")),
            "icons/folder.svg" => Some(include_bytes!("../assets/icons/folder.svg")),
            "icons/recent.svg" => Some(include_bytes!("../assets/icons/recent.svg")),
            "icons/toc.svg" => Some(include_bytes!("../assets/icons/toc.svg")),
            "icons/search.svg" => Some(include_bytes!("../assets/icons/search.svg")),
            "icons/bookmark.svg" => Some(include_bytes!("../assets/icons/bookmark.svg")),
            "icons/single-page.svg" => Some(include_bytes!("../assets/icons/single-page.svg")),
            "icons/spread-page.svg" => Some(include_bytes!("../assets/icons/spread-page.svg")),
            "icons/scroll-page.svg" => Some(include_bytes!("../assets/icons/scroll-page.svg")),
            "icons/settings-ga.svg" => Some(include_bytes!("../assets/icons/settings-ga.svg")),
            "icons/focus.svg" => Some(include_bytes!("../assets/icons/focus.svg")),
            "icons/fullscreen.svg" => Some(include_bytes!("../assets/icons/fullscreen.svg")),
            "icons/chevron-left.svg" => Some(include_bytes!("../assets/icons/chevron-left.svg")),
            "icons/chevron-right.svg" => Some(include_bytes!("../assets/icons/chevron-right.svg")),
            "icons/plus.svg" => Some(include_bytes!("../assets/icons/plus.svg")),
            "icons/close.svg" => Some(include_bytes!("../assets/icons/close.svg")),
            "icons/win-min.svg" => Some(include_bytes!("../assets/icons/win-min.svg")),
            "icons/win-max.svg" => Some(include_bytes!("../assets/icons/win-max.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        if path.is_empty() || path == "icons" || path == "icons/" {
            Ok(vec![
                "icons/k-viewer.png".into(),
                "icons/logo.svg".into(),
                "icons/file-open.svg".into(),
                "icons/folder.svg".into(),
                "icons/recent.svg".into(),
                "icons/toc.svg".into(),
                "icons/search.svg".into(),
                "icons/bookmark.svg".into(),
                "icons/single-page.svg".into(),
                "icons/spread-page.svg".into(),
                "icons/scroll-page.svg".into(),
                "icons/settings-ga.svg".into(),
                "icons/focus.svg".into(),
                "icons/fullscreen.svg".into(),
                "icons/chevron-left.svg".into(),
                "icons/chevron-right.svg".into(),
                "icons/plus.svg".into(),
                "icons/close.svg".into(),
                "icons/win-min.svg".into(),
                "icons/win-max.svg".into(),
            ])
        } else {
            Ok(Vec::new())
        }
    }
}

pub fn render_icon(icon: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    svg().path(icon.path()).size(px(size_px)).text_color(color)
}

pub fn render_app_icon(size_px: f32) -> impl IntoElement {
    img(SharedString::from("icons/k-viewer.png"))
        .size(px(size_px))
        .rounded_sm()
}

pub struct SimpleTooltip {
    text: SharedString,
    bg: Hsla,
    fg: Hsla,
    border: Hsla,
}

impl SimpleTooltip {
    pub fn new(text: impl Into<SharedString>, bg: Hsla, fg: Hsla, border: Hsla) -> Self {
        Self {
            text: text.into(),
            bg,
            fg,
            border,
        }
    }
}

impl Render for SimpleTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(self.bg)
            .text_color(self.fg)
            .border_1()
            .border_color(self.border)
            .text_xs()
            .shadow_md()
            .child(self.text.clone())
    }
}
