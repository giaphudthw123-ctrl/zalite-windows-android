//! Composer-only TextBuffer bridge; egui retains selection, clipboard and undo ownership.
use crate::vietnamese_input::{InputSource, TelexState};
use eframe::egui;
use egui::{text::CCursor, TextBuffer};
use std::ops::Range;

/// Wrap only the composer for one frame, after deciding its input provenance.
pub(super) struct ComposerTelexBuffer<'a> {
    text: &'a mut String,
    state: &'a mut TelexState,
    enabled: bool,
    source: InputSource,
}

impl<'a> ComposerTelexBuffer<'a> {
    /// `source` must be Paste/Ime/Restore when that input is present this frame.
    pub(super) fn new(
        text: &'a mut String,
        state: &'a mut TelexState,
        enabled: bool,
        source: InputSource,
    ) -> Self {
        Self {
            text,
            state,
            enabled,
            source,
        }
    }
}

impl TextBuffer for ComposerTelexBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        self.text
    }

    fn insert_text(&mut self, input: &str, cursor: usize) -> usize {
        let before = self.text.chars().count();
        self.state
            .insert(self.text, cursor, input, InputSource::Restore);
        self.text.chars().count().saturating_sub(before)
    }

    fn insert_text_at(&mut self, cursor: &mut CCursor, input: &str, limit: usize) {
        let count = self.text.chars().count();
        let allowance = limit.saturating_sub(count);
        let cutoff = input
            .char_indices()
            .nth(allowance)
            .map_or(input.len(), |(byte, _)| byte);
        // A finite char limit is a literal edit: restoring an email's raw token
        // could otherwise expand an earlier syllable beyond the widget's cap.
        let source = if self.enabled && limit == usize::MAX {
            self.source
        } else {
            InputSource::Restore
        };
        cursor.index = self
            .state
            .insert(self.text, cursor.index, &input[..cutoff], source);
        if limit == usize::MAX && matches!(self.source, InputSource::Keyboard)
            && input[..cutoff].ends_with(|ch: char| ch == ':' || ch.is_whitespace())
        {
            if let Some(next) = super::emoji_input::expand_before_cursor(self.text, cursor.index) {
                cursor.index = next;
                self.state.invalidate();
            }
        }
    }

    fn delete_char_range(&mut self, range: Range<usize>) {
        if range.start == range.end {
            return;
        }
        let count = self.text.chars().count();
        if range.start > range.end || range.end > count {
            return;
        }
        let start = self
            .text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(self.text.len()))
            .nth(range.start);
        let end = self
            .text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(self.text.len()))
            .nth(range.end);
        if let (Some(start), Some(end)) = (start, end) {
            self.text.replace_range(start..end, "");
            self.state.invalidate();
        }
    }

    fn replace_with(&mut self, input: &str) {
        self.text.clear();
        self.text.push_str(input);
        self.state.invalidate();
    }

    fn clear(&mut self) {
        self.text.clear();
        self.state.invalidate();
    }

    fn take(&mut self) -> String {
        self.state.invalidate();
        std::mem::take(self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Editor {
        ctx: egui::Context,
        text: String,
        telex: TelexState,
        time: f64,
    }
    impl Editor {
        fn new() -> Self {
            let mut editor = Self {
                ctx: Default::default(),
                text: String::new(),
                telex: Default::default(),
                time: 0.0,
            };
            editor.frame(vec![], InputSource::Keyboard);
            editor
        }
        fn frame(&mut self, events: Vec<egui::Event>, source: InputSource) {
            self.time += 0.25;
            let _ = self.ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 200.0),
                    )),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut buffer =
                            ComposerTelexBuffer::new(&mut self.text, &mut self.telex, true, source);
                        ui.add(egui::TextEdit::singleline(&mut buffer).id_source("telex-test"))
                            .request_focus();
                    });
                },
            );
        }
        fn type_keys(&mut self, input: &str) {
            for ch in input.chars() {
                self.frame(
                    vec![egui::Event::Text(ch.to_string())],
                    InputSource::Keyboard,
                );
            }
        }
        fn key(&mut self, key: egui::Key, mut modifiers: egui::Modifiers) {
            // winit maps Windows Ctrl to the portable command modifier too.
            modifiers.command |= modifiers.ctrl;
            self.frame(
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                InputSource::Keyboard,
            );
        }
    }
    #[test]
    fn native_text_edit_composes_and_backspace_deletes_a_character() {
        let mut editor = Editor::new();
        editor.type_keys("tieengs");
        assert_eq!(editor.text, "tiếng");
        editor.key(egui::Key::Backspace, egui::Modifiers::NONE);
        assert_eq!(editor.text, "tiến");
        editor.type_keys("g");
        assert_eq!(editor.text, "tiếng");
    }
    #[test]
    fn keyboard_expands_emoji_shortcuts_after_a_pasted_mention() {
        let mut editor = Editor::new();
        editor.frame(vec![egui::Event::Paste("@Trí Tâm ".into())], InputSource::Paste);
        editor.type_keys(":skull: /-strong ");
        assert_eq!(editor.text, "@Trí Tâm 💀 👍 ");
    }
    #[test]
    fn selection_replacement_and_paste_stay_owned_by_text_edit() {
        let mut editor = Editor::new();
        editor.type_keys("tieengs");
        editor.key(egui::Key::A, egui::Modifiers::CTRL);
        editor.type_keys("Vieetj");
        assert_eq!(editor.text, "Việt");
        editor.key(egui::Key::A, egui::Modifiers::CTRL);
        editor.frame(
            vec![egui::Event::Paste("tieengs tiếng 🙂".into())],
            InputSource::Paste,
        );
        assert_eq!(editor.text, "tieengs tiếng 🙂");
    }
    #[test]
    fn undo_redo_restore_visible_composed_text_without_reprocessing() {
        let mut editor = Editor::new();
        editor.type_keys("tieengs ");
        editor.time += 2.0;
        editor.frame(vec![], InputSource::Keyboard);
        editor.type_keys("Vieetj");
        let before = editor.text.clone();
        editor.time += 2.0;
        editor.key(egui::Key::Z, egui::Modifiers::CTRL);
        assert_ne!(editor.text, before);
        // Ctrl+Y is the native Windows redo chord in egui0.29.
        editor.key(egui::Key::Y, egui::Modifiers::CTRL);
        assert_eq!(editor.text, before);
    }
    #[test]
    fn ime_commit_is_literal_and_invalid_ranges_do_not_panic() {
        let mut editor = Editor::new();
        editor.frame(
            vec![egui::Event::Ime(egui::ImeEvent::Enabled)],
            InputSource::Ime,
        );
        editor.frame(
            vec![egui::Event::Ime(egui::ImeEvent::Preedit("tiếng".into()))],
            InputSource::Ime,
        );
        editor.frame(
            vec![egui::Event::Ime(egui::ImeEvent::Commit("tiếng".into()))],
            InputSource::Ime,
        );
        assert_eq!(editor.text, "tiếng");
        let mut buffer = ComposerTelexBuffer::new(
            &mut editor.text,
            &mut editor.telex,
            true,
            InputSource::Keyboard,
        );
        buffer.delete_char_range(99..100);
        assert_eq!(buffer.as_str(), "tiếng");
    }
    #[test]
    fn direct_mode_and_char_limit_preserve_literal_input() {
        let mut state = TelexState::default();
        let mut text = String::new();
        let mut buffer =
            ComposerTelexBuffer::new(&mut text, &mut state, false, InputSource::Keyboard);
        let mut cursor = CCursor::new(0);
        buffer.insert_text_at(&mut cursor, "tieengs", usize::MAX);
        assert_eq!(buffer.as_str(), "tieengs");
        buffer.replace_with("");
        buffer.insert_text_at(&mut CCursor::new(0), "🙂abc", 2);
        assert_eq!(buffer.as_str(), "🙂a");
    }
}
