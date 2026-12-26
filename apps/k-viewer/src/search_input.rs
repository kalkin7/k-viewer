//! Korean IME-safe single-line GPUI text input implementing `EntityInputHandler` (R05 / T08).
//! Guarantees composition (`marked_range`) blocks Enter submit and stops all keys from leaking
//! to reader shortcuts while focused.

use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    Pixels, Point, Render, SharedString, Styled, TextRun, UTF16Selection, Window, canvas, div, px,
};
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

/// Pure UTF-8 / UTF-16 state machine for Korean IME composition safety (unit-testable without GUI).
#[derive(Debug, Clone, Default)]
pub struct SearchInputState {
    pub text: String,
    pub selected_range: Range<usize>,
    pub marked_range: Option<Range<usize>>,
}

impl SearchInputState {
    #[allow(clippy::too_many_arguments)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_composing(&self) -> bool {
        self.marked_range.is_some()
    }

    pub fn should_submit_on_enter(&self) -> bool {
        !self.is_composing()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.selected_range = 0..0;
        self.marked_range = None;
    }

    pub fn set_text(&mut self, value: &str) {
        self.text = value.to_string();
        let len = self.text.len();
        self.selected_range = len..len;
        self.marked_range = None;
    }

    pub fn offset_to_utf16(&self, offset: usize) -> usize {
        let off = self.clamp_boundary(offset);
        self.text[..off].encode_utf16().count()
    }

    pub fn offset_from_utf16(&self, utf16_offset: usize) -> usize {
        let mut units = 0usize;
        for (byte_idx, ch) in self.text.char_indices() {
            if units >= utf16_offset {
                return byte_idx;
            }
            units += ch.len_utf16();
        }
        self.text.len()
    }

    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }

    fn clamp_boundary(&self, mut off: usize) -> usize {
        off = off.min(self.text.len());
        while off > 0 && !self.text.is_char_boundary(off) {
            off -= 1;
        }
        off
    }

    pub fn replace_text_in_range(&mut self, range_utf16: Option<Range<usize>>, new_text: &str) {
        let range = range_utf16
            .map(|r| self.range_from_utf16(&r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end.max(start));
        self.text.replace_range(start..end, new_text);
        let caret = start + new_text.len();
        self.selected_range = caret..caret;
        self.marked_range = None;
    }

    pub fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
    ) {
        let range = range_utf16
            .map(|r| self.range_from_utf16(&r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end.max(start));
        self.text.replace_range(start..end, new_text);
        let new_end = start + new_text.len();
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(start..new_end)
        };
        if let Some(sel) = new_selected_range_utf16 {
            let rel_s = self.offset_from_utf16(self.offset_to_utf16(start) + sel.start);
            let rel_e = self.offset_from_utf16(self.offset_to_utf16(start) + sel.end);
            self.selected_range = rel_s..rel_e.max(rel_s);
        } else {
            self.selected_range = new_end..new_end;
        }
    }

    pub fn unmark_text(&mut self) {
        self.marked_range = None;
    }

    pub fn backspace(&mut self) {
        if self.selected_range.start != self.selected_range.end {
            self.replace_text_in_range(None, "");
            return;
        }
        let end = self.clamp_boundary(self.selected_range.start);
        if end == 0 {
            return;
        }
        let start = self.text[..end]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.text.replace_range(start..end, "");
        self.selected_range = start..start;
        self.marked_range = None;
    }

    pub fn delete(&mut self) {
        if self.selected_range.start != self.selected_range.end {
            self.replace_text_in_range(None, "");
            return;
        }
        let start = self.clamp_boundary(self.selected_range.end);
        if start >= self.text.len() {
            return;
        }
        let next_len = self.text[start..]
            .graphemes(true)
            .next()
            .map(str::len)
            .unwrap_or(1);
        let end = (start + next_len).min(self.text.len());
        self.text.replace_range(start..end, "");
        self.selected_range = start..start;
        self.marked_range = None;
    }

    pub fn move_left(&mut self) {
        let cur = self.clamp_boundary(self.selected_range.start);
        let prev = self.text[..cur]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.selected_range = prev..prev;
    }

    pub fn move_right(&mut self) {
        let cur = self.clamp_boundary(self.selected_range.end);
        let next_len = self.text[cur..]
            .graphemes(true)
            .next()
            .map(str::len)
            .unwrap_or(0);
        let next = (cur + next_len).min(self.text.len());
        self.selected_range = next..next;
    }

    pub fn move_home(&mut self) {
        self.selected_range = 0..0;
    }

    pub fn move_end(&mut self) {
        let len = self.text.len();
        self.selected_range = len..len;
    }

    pub fn select_all(&mut self) {
        self.selected_range = 0..self.text.len();
    }
}

pub type SubmitCallback = Rc<dyn Fn(String, bool, &mut Window, &mut Context<SearchInput>)>;
pub type CancelCallback = Rc<dyn Fn(&mut Window, &mut Context<SearchInput>)>;

pub struct SearchInput {
    pub state: SearchInputState,
    pub focus_handle: FocusHandle,
    pub bg: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub border: Hsla,
    id: SharedString,
    placeholder: SharedString,
    last_bounds: Option<Bounds<Pixels>>,
    on_submit: SubmitCallback,
    on_cancel: CancelCallback,
}

impl SearchInput {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        focus_handle: FocusHandle,
        bg: Hsla,
        fg: Hsla,
        muted: Hsla,
        accent: Hsla,
        border: Hsla,
        on_submit: SubmitCallback,
        on_cancel: CancelCallback,
    ) -> Self {
        Self {
            state: SearchInputState::new(),
            focus_handle,
            bg,
            fg,
            muted,
            accent,
            border,
            id: SharedString::from("search-input-box"),
            placeholder: SharedString::from("검색어 입력 (한글 IME)"),
            last_bounds: None,
            on_submit,
            on_cancel,
        }
    }

    pub fn with_id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }

    pub fn with_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn set_text(&mut self, text: &str, window: &Window) {
        self.state.set_text(text);
        window.notify_text_input_changed(&self.focus_handle);
    }

    pub fn set_colors(&mut self, bg: Hsla, fg: Hsla, muted: Hsla, accent: Hsla, border: Hsla) {
        self.bg = bg;
        self.fg = fg;
        self.muted = muted;
        self.accent = accent;
        self.border = border;
    }

    pub fn text(&self) -> &str {
        &self.state.text
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
    }

    pub fn clear(&mut self, window: &Window) {
        self.state.clear();
        window.notify_text_input_changed(&self.focus_handle);
    }

    pub fn select_all(&mut self) {
        self.state.select_all();
    }
}

impl Focusable for SearchInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for SearchInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.state.range_from_utf16(&range_utf16);
        actual_range.replace(self.state.range_to_utf16(&range));
        Some(self.state.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.state.range_to_utf16(&self.state.selected_range),
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.state
            .marked_range
            .as_ref()
            .map(|r| self.state.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.state.unmark_text();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.replace_text_in_range(range_utf16, text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state
            .replace_and_mark_text_in_range(range_utf16, new_text, new_selected_range);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.offset_to_utf16(self.state.selected_range.end))
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.text.encode_utf16().count())
    }
}

impl Render for SearchInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let view = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let bg = self.bg;
        let fg = self.fg;
        let muted = self.muted;
        let accent = self.accent;
        let border = if focused { accent } else { self.border };
        let display = if self.state.text.is_empty() {
            None
        } else {
            Some(self.state.text.clone())
        };
        let is_composing = self.state.is_composing();

        let ime_layer = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                view.update(cx, |this, _| {
                    this.last_bounds = Some(bounds);
                });
                window.handle_input(&focus_handle, ElementInputHandler::new(bounds, view), cx);
            },
        )
        .size_full();

        let label_el = match display {
            Some(t) => div()
                .text_xs()
                .text_color(fg)
                .when_underline_composing(is_composing, accent)
                .child(if focused { format!("{t}|") } else { t }),
            None => div().text_xs().text_color(muted).child(if focused {
                SharedString::from("|")
            } else {
                self.placeholder.clone()
            }),
        };

        // Dummy reference keeps TextRun import used cleanly on strict clippy.
        let _ = std::mem::size_of::<TextRun>();

        div()
            .id(self.id.clone())
            .relative()
            .track_focus(&self.focus_handle)
            .w_full()
            .h(px(30.0))
            .px_2()
            .rounded_md()
            .bg(bg)
            .border_1()
            .border_color(border)
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(w, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| {
                let ks = &ev.keystroke;
                // Only stop propagation for non-character editing/control keys.
                // On Windows, stopping propagation causes translate_accelerator to skip
                // TranslateMessage(), which suppresses WM_CHAR for English, digits, symbols, and Space.
                // KViewerApp::handle_key_down already returns early while an input is focused.
                if !should_consume_keydown_in_input(
                    this.state.is_composing(),
                    ks.modifiers.control,
                    ks.modifiers.alt,
                    &ks.key,
                ) {
                    return;
                }
                cx.stop_propagation();
                let key = ks.key.to_ascii_lowercase();
                if ks.modifiers.control && !ks.modifiers.alt {
                    match key.as_str() {
                        "a" => {
                            this.state.select_all();
                            cx.notify();
                        }
                        "c" => {
                            if !this.state.text.is_empty() {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    this.state.text.clone(),
                                ));
                            }
                        }
                        "v" => {
                            if let Some(item) = cx.read_from_clipboard()
                                && let Some(pasted) = item.text()
                            {
                                let clean = pasted.replace(['\r', '\n'], " ");
                                this.state.replace_text_in_range(None, &clean);
                                cx.notify();
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                match key.as_str() {
                    "enter" | "return" => {
                        if this.state.should_submit_on_enter() {
                            let cb = Rc::clone(&this.on_submit);
                            let q = this.state.text.clone();
                            cb(q, ks.modifiers.shift, w, cx);
                        }
                    }
                    "escape" => {
                        let cb = Rc::clone(&this.on_cancel);
                        cb(w, cx);
                    }
                    "backspace" => {
                        this.state.backspace();
                        cx.notify();
                    }
                    "delete" => {
                        this.state.delete();
                        cx.notify();
                    }
                    "left" => {
                        this.state.move_left();
                        cx.notify();
                    }
                    "right" => {
                        this.state.move_right();
                        cx.notify();
                    }
                    "home" => {
                        this.state.move_home();
                        cx.notify();
                    }
                    "end" => {
                        this.state.move_end();
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(label_el)
            .child(div().absolute().inset_0().child(ime_layer))
    }
}

/// Returns true only for non-character editing/control keys that `SearchInput::on_key_down`
/// handles directly and should stop from bubbling/calling `TranslateMessage`.
/// Printable keys (English, digits, symbols, Space) and active IME composition keys MUST
/// return `false` so `gpui_platform_windows` runs `TranslateMessage` -> `WM_CHAR` / IME.
pub fn should_consume_keydown_in_input(
    is_composing: bool,
    ctrl: bool,
    alt: bool,
    key: &str,
) -> bool {
    if is_composing {
        return false;
    }
    if ctrl && !alt {
        return true;
    }
    matches!(
        key.to_ascii_lowercase().as_str(),
        "enter"
            | "return"
            | "escape"
            | "backspace"
            | "delete"
            | "left"
            | "right"
            | "home"
            | "end"
            | "up"
            | "down"
            | "pageup"
            | "pagedown"
            | "tab"
    )
}

trait ComposeStyleExt: Styled + Sized {
    fn when_underline_composing(self, composing: bool, accent: Hsla) -> Self {
        if composing {
            self.border_b_1().border_color(accent)
        } else {
            self
        }
    }
}

impl<T: Styled> ComposeStyleExt for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t08_ime_composition_state_guards_enter_and_reader_keys() {
        let mut st = SearchInputState::new();
        assert!(st.should_submit_on_enter());

        // Start Hangul IME composition: "ㄱ" -> "가" -> "강"
        st.replace_and_mark_text_in_range(None, "ㄱ", None);
        assert!(st.is_composing());
        assert!(
            !st.should_submit_on_enter(),
            "Enter must not submit during composition"
        );

        st.replace_and_mark_text_in_range(None, "가", None);
        assert_eq!(st.text, "가");
        assert!(st.is_composing());

        st.replace_text_in_range(None, "강");
        assert_eq!(st.text, "강");
        assert!(!st.is_composing());
        assert!(st.should_submit_on_enter());

        // UTF-16 offset round-trip with Hangul + emoji
        st.set_text("가😀나");
        assert_eq!(st.offset_to_utf16("가".len()), 1);
        assert_eq!(st.offset_to_utf16("가😀".len()), 3);
        assert_eq!(st.offset_from_utf16(3), "가😀".len());
    }

    #[test]
    fn windows_wm_char_keys_are_not_consumed_in_keydown() {
        // Printable keys must propagate so Windows calls TranslateMessage -> WM_CHAR.
        for key in ["a", "Z", "0", "5", " ", "space", "%", "-", "."] {
            assert!(
                !should_consume_keydown_in_input(false, false, false, key),
                "printable key {key:?} must not be consumed in on_key_down"
            );
        }
        // AltGr combinations (Ctrl+Alt) must also pass through for character translation.
        assert!(!should_consume_keydown_in_input(false, true, true, "q"));

        // Any key during active IME composition must not be consumed.
        for key in ["enter", "backspace", "left", "a", "space"] {
            assert!(!should_consume_keydown_in_input(true, false, false, key));
        }

        // Control/editing keys must be consumed when not composing.
        for key in [
            "enter",
            "return",
            "escape",
            "backspace",
            "delete",
            "left",
            "right",
            "home",
            "end",
            "up",
            "down",
            "pageup",
            "pagedown",
            "tab",
        ] {
            assert!(
                should_consume_keydown_in_input(false, false, false, key),
                "editing key {key:?} must be consumed"
            );
        }
        for key in ["a", "c", "v"] {
            assert!(should_consume_keydown_in_input(false, true, false, key));
        }
    }
}
