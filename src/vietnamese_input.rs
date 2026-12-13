//! Bounded, application-local Telex composition over Unicode scalar cursors.
use bamboo_core::{Config, Engine, InputMethod, Mode};

const MAX_TOKEN_BYTES: usize = 1024;

/// Where an insertion originated; only ordinary keyboard text is composed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSource {
    Keyboard,
    Paste,
    Ime,
    Restore,
}

/// One composer engine with a bounded active token, never a history of messages.
pub struct TelexState {
    engine: Engine,
    expected_cursor: Option<usize>,
    token_start: usize,
    raw_token: String,
    displayed_token: String,
    active_chars: usize,
    literal_token: bool,
    tracking_token: bool,
    code: bool,
}

impl Default for TelexState {
    fn default() -> Self {
        let config = Config {
            extended_onsets: false,
            ..Config::default()
        };
        let mut engine = Engine::with_config(InputMethod::telex(), config);
        engine.set_full_text_tracking(false);
        Self {
            engine,
            expected_cursor: None,
            token_start: 0,
            raw_token: String::new(),
            displayed_token: String::new(),
            active_chars: 0,
            literal_token: false,
            tracking_token: true,
            code: false,
        }
    }
}

impl TelexState {
    /// Clear only composition state after a focus, account, mode or document change.
    pub fn invalidate(&mut self) {
        self.engine.reset();
        self.expected_cursor = None;
        self.raw_token.clear();
        self.displayed_token.clear();
        self.active_chars = 0;
        self.literal_token = false;
        self.tracking_token = true;
        self.code = false;
    }

    /// Insert at a Unicode scalar cursor and return the new scalar cursor.
    ///
    /// Paste, IME and restored text stay literal. An out-of-range cursor is rejected
    /// without changing the document. Unsupported composition edits fall back to
    /// literal insertion rather than deleting text outside the owned preedit.
    pub fn insert(
        &mut self,
        text: &mut String,
        cursor: usize,
        input: &str,
        source: InputSource,
    ) -> usize {
        let count = text.chars().count();
        if cursor > count {
            self.invalidate();
            return count;
        }
        if input.is_empty() {
            return cursor;
        }
        if source != InputSource::Keyboard {
            self.invalidate();
            return insert_literal(text, cursor, input);
        }
        self.synchronize(text, cursor);
        let mut cursor = cursor;
        for key in input.chars() {
            cursor = self.insert_key(text, cursor, key);
        }
        cursor
    }

    fn synchronize(&mut self, text: &str, cursor: usize) {
        let same = self.expected_cursor == Some(cursor)
            && scalar_slice(text, self.token_start, cursor) == Some(self.displayed_token.as_str());
        if same {
            return;
        }
        self.invalidate();
        let byte = scalar_byte(text, cursor).unwrap_or(text.len());
        let prefix = &text[..byte];
        self.code = prefix.bytes().filter(|byte| *byte == b'`').count() % 2 != 0;
        let start = prefix.rfind(char::is_whitespace).map_or(0, |i| {
            i + prefix[i..].chars().next().map_or(0, char::len_utf8)
        });
        let token = &prefix[start..];
        self.token_start = prefix[..start].chars().count();
        self.literal_token = self.code || protected_token(token);
        self.expected_cursor = Some(cursor);
        if token.len() > MAX_TOKEN_BYTES {
            self.stop_tracking(cursor);
            return;
        }
        self.raw_token.push_str(token);
        self.displayed_token.push_str(token);
        if !self.literal_token {
            let word = token
                .rsplit(|ch: char| !is_latin_letter(ch))
                .next()
                .unwrap_or("");
            if word.chars().count() <= 32 {
                self.engine.rebuild_from_text(word);
                if self.engine.output() == word {
                    self.active_chars = word.chars().count();
                } else {
                    self.engine.reset();
                }
            }
        }
    }

    fn insert_key(&mut self, text: &mut String, cursor: usize, key: char) -> usize {
        if key.is_whitespace() {
            // A boundary clears the engine preedit. Applying its empty-output delta
            // to the document would remove the word that is already visible there.
            self.engine.commit();
            let next = insert_literal(text, cursor, key.encode_utf8(&mut [0; 4]));
            self.clear_token(next);
            return next;
        }
        if !self.tracking_token {
            let next = insert_literal(text, cursor, key.encode_utf8(&mut [0; 4]));
            self.token_start = next;
            self.expected_cursor = Some(next);
            return next;
        }
        if self.raw_token.len() + key.len_utf8() > MAX_TOKEN_BYTES {
            let cursor = self.restore_raw(text, cursor);
            self.stop_tracking(cursor);
            return self.insert_key(text, cursor, key);
        }
        self.raw_token.push(key);
        if key == '`' {
            self.code = !self.code;
        }
        if self.literal_token || self.code || protected_token(&self.raw_token) {
            self.literal_token = true;
            let next = self.restore_raw(text, cursor);
            self.engine.commit();
            self.active_chars = 0;
            self.expected_cursor = Some(next);
            return next;
        }
        let next = if key.is_ascii_alphabetic() {
            self.compose_letter(text, cursor, key)
        } else {
            self.engine.commit();
            self.active_chars = 0;
            insert_literal(text, cursor, key.encode_utf8(&mut [0; 4]))
        };
        self.update_display(text, next);
        next
    }

    fn compose_letter(&mut self, text: &mut String, cursor: usize, key: char) -> usize {
        let edit = self.engine.process_key_edit(key, Mode::Vietnamese);
        let owned = if edit.committed { 0 } else { self.active_chars };
        if edit.delete_chars > owned || edit.delete_chars > cursor {
            self.engine.reset();
            self.active_chars = 0;
            self.literal_token = true;
            return insert_literal(text, cursor, key.encode_utf8(&mut [0; 4]));
        }
        let start = cursor - edit.delete_chars;
        let Some(byte_start) = scalar_byte(text, start) else {
            return cursor;
        };
        let Some(byte_end) = scalar_byte(text, cursor) else {
            return cursor;
        };
        text.replace_range(byte_start..byte_end, edit.insert);
        let inserted = edit.insert.chars().count();
        self.active_chars = owned - edit.delete_chars + inserted;
        start + inserted
    }

    fn restore_raw(&mut self, text: &mut String, cursor: usize) -> usize {
        let Some(start) = scalar_byte(text, self.token_start) else {
            return cursor;
        };
        let Some(end) = scalar_byte(text, cursor) else {
            return cursor;
        };
        text.replace_range(start..end, &self.raw_token);
        self.displayed_token.clone_from(&self.raw_token);
        self.token_start + self.raw_token.chars().count()
    }

    fn update_display(&mut self, text: &str, cursor: usize) {
        self.displayed_token.clear();
        if let Some(token) = scalar_slice(text, self.token_start, cursor) {
            if token.len() <= MAX_TOKEN_BYTES {
                self.displayed_token.push_str(token);
            } else {
                self.stop_tracking(cursor);
            }
        }
        self.expected_cursor = Some(cursor);
    }

    fn clear_token(&mut self, cursor: usize) {
        self.engine.reset();
        self.raw_token.clear();
        self.displayed_token.clear();
        self.active_chars = 0;
        self.literal_token = self.code;
        self.tracking_token = true;
        self.token_start = cursor;
        self.expected_cursor = Some(cursor);
    }

    fn stop_tracking(&mut self, cursor: usize) {
        self.clear_token(cursor);
        self.literal_token = true;
        self.tracking_token = false;
    }
}

fn insert_literal(text: &mut String, cursor: usize, input: &str) -> usize {
    if let Some(byte) = scalar_byte(text, cursor) {
        text.insert_str(byte, input);
    }
    cursor + input.chars().count()
}

fn scalar_byte(text: &str, cursor: usize) -> Option<usize> {
    text.char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
        .nth(cursor)
}

fn scalar_slice(text: &str, start: usize, end: usize) -> Option<&str> {
    if start > end {
        return None;
    }
    text.get(scalar_byte(text, start)?..scalar_byte(text, end)?)
}

fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || matches!(ch, '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}')
}

fn protected_token(raw: &str) -> bool {
    if raw.contains(['@', '\\', '_', '`']) || raw.starts_with('/') {
        return true;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("www.")
        || ["http:", "https:", "ftp:", "file:"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
    {
        return true;
    }
    let Some((name, suffix)) = lower.rsplit_once('.') else {
        return false;
    };
    !name.is_empty()
        && matches!(
            suffix,
            "com"
                | "net"
                | "org"
                | "vn"
                | "io"
                | "me"
                | "dev"
                | "app"
                | "edu"
                | "gov"
                | "co"
                | "info"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compose(raw: &str) -> String {
        let mut state = TelexState::default();
        let mut text = String::new();
        let mut cursor = 0;
        for ch in raw.chars() {
            cursor = state.insert(
                &mut text,
                cursor,
                ch.encode_utf8(&mut [0; 4]),
                InputSource::Keyboard,
            );
        }
        text
    }
    #[test]
    fn telex_sentence_boundaries_never_remove_committed_words() {
        assert_eq!(compose("tieengs Vieetj dduwowcj. "), "tiếng Việt được. ");
        assert_eq!(compose("aw aa dd ass asf"), "ă â đ as à");
        assert_eq!(compose("how law test"), "hơ lă tét");
    }
    #[test]
    fn commands_urls_email_and_code_restore_literal_keys() {
        for raw in [
            "/tieengs",
            "https://test.com/ass",
            "test@example.com",
            "test.com",
            "www.test.vn",
            "`test how`",
            "some_name",
        ] {
            assert_eq!(compose(raw), raw, "protected token: {raw}");
        }
        assert_eq!(compose("tieengs."), "tiếng.");
        assert_eq!(compose("tieengs:"), "tiếng:");
    }
    #[test]
    fn unicode_cursors_reanchor_without_touching_surrounding_text() {
        let mut state = TelexState::default();
        let mut text = "🙂 tiến cuối".to_string();
        let cursor = state.insert(&mut text, 6, "g", InputSource::Keyboard);
        assert_eq!(text, "🙂 tiếng cuối");
        assert_eq!(cursor, 7);
        let before = text.clone();
        assert_eq!(
            state.insert(&mut text, usize::MAX, "x", InputSource::Keyboard),
            before.chars().count()
        );
        assert_eq!(text, before);
    }
    #[test]
    fn literal_sources_do_not_recompose_unicode_or_ascii() {
        for source in [InputSource::Paste, InputSource::Ime, InputSource::Restore] {
            let mut state = TelexState::default();
            let mut text = String::new();
            let end = state.insert(&mut text, 0, "tieengs tiếng 🙂", source);
            assert_eq!(text, "tieengs tiếng 🙂");
            assert_eq!(end, text.chars().count());
        }
    }
    #[test]
    fn long_tokens_and_engine_forced_commits_never_delete_prior_text() {
        let raw = "x".repeat(4096);
        let mut state = TelexState::default();
        let mut text = "Tin đã có. ".to_string();
        let mut cursor = text.chars().count();
        for ch in raw.chars() {
            cursor = state.insert(
                &mut text,
                cursor,
                ch.encode_utf8(&mut [0; 4]),
                InputSource::Keyboard,
            );
            assert!(state.raw_token.len() <= MAX_TOKEN_BYTES);
            assert!(state.displayed_token.len() <= MAX_TOKEN_BYTES);
        }
        assert_eq!(text, format!("Tin đã có. {raw}"));
        assert_eq!(cursor, text.chars().count());
    }
}
