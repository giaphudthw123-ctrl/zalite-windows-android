//! App-local Telex preferences and a draft editor; persistence belongs to the GUI worker.
use eframe::egui::{self, InputState, Key, Modifiers};
use serde::{Deserialize, Deserializer, Serialize};

/// User-selected physical modifier chord, independent of OS keyboard settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct ToggleShortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Default for ToggleShortcut {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: false,
            shift: true,
            key: "Space".into(),
        }
    }
}

/// Telex starts enabled as requested; direct English mode is an explicit toggle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct KeyboardPreferences {
    pub enabled: bool,
    pub shortcut: ToggleShortcut,
}

impl Default for KeyboardPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            shortcut: ToggleShortcut::default(),
        }
    }
}

impl<'de> Deserialize<'de> for ToggleShortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let mut shortcut = Self::default();
        if let Some(value) = value.get("ctrl").and_then(serde_json::Value::as_bool) {
            shortcut.ctrl = value;
        }
        if let Some(value) = value.get("alt").and_then(serde_json::Value::as_bool) {
            shortcut.alt = value;
        }
        if let Some(value) = value.get("shift").and_then(serde_json::Value::as_bool) {
            shortcut.shift = value;
        }
        if let Some(value) = value.get("key").and_then(serde_json::Value::as_str) {
            shortcut.key = value.into();
        }
        Ok(normalized_shortcut(&shortcut).unwrap_or_default())
    }
}

impl<'de> Deserialize<'de> for KeyboardPreferences {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_preferences_or_default(deserializer)
    }
}

/// Recover each new preference field without resetting unrelated AppSettings.
pub(super) fn deserialize_preferences_or_default<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<KeyboardPreferences, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let enabled = value
        .get("enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let shortcut = value
        .get("shortcut")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    Ok(KeyboardPreferences { enabled, shortcut })
}

fn normalized_key(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 8 || !value.is_ascii() {
        return None;
    }
    if value.eq_ignore_ascii_case("space") || value == " " {
        return Some("Space".into());
    }
    let uppercase = value.to_ascii_uppercase();
    if uppercase.len() == 1 && uppercase.as_bytes()[0].is_ascii_alphabetic() {
        return Some(uppercase);
    }
    let function = uppercase.strip_prefix('F')?.parse::<u8>().ok()?;
    (1..=12).contains(&function).then(|| format!("F{function}"))
}

/// Validate the chord before using it or committing an editor draft.
pub(super) fn normalized_shortcut(shortcut: &ToggleShortcut) -> Result<ToggleShortcut, String> {
    if !shortcut.ctrl && !shortcut.alt {
        return Err("Cần chọn Ctrl hoặc Alt cùng phím chuyển.".into());
    }
    let key = normalized_key(&shortcut.key)
        .ok_or_else(|| "Chọn Space, một chữ A–Z hoặc F1–F12.".to_string())?;
    let reserved = (shortcut.alt && matches!(key.as_str(), "F4" | "Space" | "A"))
        || (shortcut.ctrl && matches!(key.as_str(), "Q" | "F"))
        || (shortcut.ctrl && shortcut.shift && matches!(key.as_str(), "P" | "A" | "X"))
        || (shortcut.ctrl
            && !shortcut.alt
            && matches!(
                key.as_str(),
                "A" | "C" | "V" | "X" | "Z" | "Y" | "W" | "H" | "U" | "K"
            ));
    if reserved {
        return Err(
            "Tổ hợp này đang dùng cho chỉnh sửa, tìm kiếm hoặc thoát. Hãy chọn tổ hợp khác.".into(),
        );
    }
    Ok(ToggleShortcut {
        key,
        ..shortcut.clone()
    })
}

/// Render a stable, human-readable chord label, never raw malformed configuration.
pub(super) fn shortcut_label(shortcut: &ToggleShortcut) -> String {
    let Ok(shortcut) = normalized_shortcut(shortcut) else {
        return "Chưa hợp lệ".into();
    };
    let mut parts = Vec::with_capacity(4);
    if shortcut.ctrl {
        parts.push("Ctrl");
    }
    if shortcut.alt {
        parts.push("Alt");
    }
    if shortcut.shift {
        parts.push("Shift");
    }
    parts.push(&shortcut.key);
    parts.join("+")
}

fn matches_modifiers(modifiers: Modifiers, shortcut: &ToggleShortcut) -> bool {
    modifiers.ctrl == shortcut.ctrl
        && modifiers.alt == shortcut.alt
        && modifiers.shift == shortcut.shift
        && !modifiers.mac_cmd
}

/// Consume only the exact configured chord; repeats never toggle again.
/// The caller gates composer focus, modal capture and OS IME composition first.
pub(super) fn consume_toggle(input: &mut InputState, shortcut: &ToggleShortcut) -> bool {
    let Ok(shortcut) = normalized_shortcut(shortcut) else {
        return false;
    };
    let Some(key) = Key::from_name(&shortcut.key) else {
        return false;
    };
    let mut triggered = false;
    let mut index = 0;
    while index < input.events.len() {
        let matching = match &input.events[index] {
            egui::Event::Key {
                key: event_key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if *event_key == key && matches_modifiers(*modifiers, &shortcut) => Some(!repeat),
            _ => None,
        };
        if let Some(fresh) = matching {
            triggered |= fresh;
            input.events.remove(index);
            remove_generated_text(&mut input.events, index, &shortcut.key);
        } else {
            index += 1;
        }
    }
    triggered
}

fn remove_generated_text(events: &mut Vec<egui::Event>, start: usize, key: &str) {
    for index in start..events.len() {
        match &events[index] {
            egui::Event::Key { .. } => break,
            egui::Event::Text(text)
                if (key == "Space" && text == " ")
                    || (key.len() == 1 && text.eq_ignore_ascii_case(key)) =>
            {
                events.remove(index);
                break;
            }
            _ => {}
        }
    }
}

/// Preview-only draft. Apply returns a candidate; the worker owns durable persistence.
#[derive(Clone)]
pub(super) struct KeyboardEditorState {
    pub draft: KeyboardPreferences,
    pub last_committed: KeyboardPreferences,
    pub save_error: Option<String>,
}

impl KeyboardEditorState {
    pub(super) fn new(settings: KeyboardPreferences) -> Self {
        Self {
            draft: settings.clone(),
            last_committed: settings,
            save_error: None,
        }
    }
    pub(super) fn dirty(&self) -> bool {
        self.draft != self.last_committed
    }
    pub(super) fn pending(&self) -> Option<KeyboardPreferences> {
        if !self.dirty() {
            return None;
        }
        Some(KeyboardPreferences {
            enabled: self.draft.enabled,
            shortcut: normalized_shortcut(&self.draft.shortcut).ok()?,
        })
    }
    pub(super) fn cancel(&mut self) {
        self.draft.clone_from(&self.last_committed);
        self.save_error = None;
    }
    pub(super) fn reset(&mut self) {
        self.draft = KeyboardPreferences::default();
        self.save_error = None;
    }
    pub(super) fn mark_applied(&mut self, settings: KeyboardPreferences) {
        self.draft = settings.clone();
        self.last_committed = settings;
        self.save_error = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyboardEditorAction {
    None,
    Apply,
    Cancel,
}

/// Draw local controls without emitting settings saves during gestures.
pub(super) fn editor(ui: &mut egui::Ui, state: &mut KeyboardEditorState) -> KeyboardEditorAction {
    ui.heading("Bàn phím tiếng Việt");
    ui.checkbox(&mut state.draft.enabled, "Bật Telex trong Zalite");
    ui.label("VI · Telex để gõ tiếng Việt; EN · Gõ trực tiếp nếu dùng bộ gõ hệ thống.");
    shortcut_controls(ui, &mut state.draft.shortcut);
    ui.label(format!(
        "Phím chuyển: {}",
        shortcut_label(&state.draft.shortcut)
    ));
    ui.label("Phím tắt chỉ chuyển kiểu gõ trong khung soạn tin.");
    if let Err(message) = normalized_shortcut(&state.draft.shortcut) {
        ui.colored_label(ui.visuals().error_fg_color, message);
    }
    if let Some(message) = &state.save_error {
        ui.colored_label(ui.visuals().error_fg_color, message);
    }
    if state.dirty() {
        ui.label("Chưa áp dụng thay đổi");
    }
    let mut action = KeyboardEditorAction::None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(state.pending().is_some(), egui::Button::new("Áp dụng"))
            .clicked()
        {
            action = KeyboardEditorAction::Apply;
        }
        if ui.button("Hủy thay đổi").clicked() {
            state.cancel();
            action = KeyboardEditorAction::Cancel;
        }
        if ui.button("Khôi phục mặc định").clicked() {
            state.reset();
        }
    });
    action
}

fn shortcut_controls(ui: &mut egui::Ui, shortcut: &mut ToggleShortcut) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Tổ hợp chuyển VI/EN:");
        ui.checkbox(&mut shortcut.ctrl, "Ctrl");
        ui.checkbox(&mut shortcut.alt, "Alt");
        ui.checkbox(&mut shortcut.shift, "Shift");
        egui::ComboBox::from_id_salt("telex_toggle_key")
            .selected_text(&shortcut.key)
            .width(90.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut shortcut.key, "Space".into(), "Space");
                for letter in 'A'..='Z' {
                    let key = letter.to_string();
                    ui.selectable_value(&mut shortcut.key, key.clone(), key);
                }
                for function in 1..=12 {
                    let key = format!("F{function}");
                    ui.selectable_value(&mut shortcut.key, key.clone(), key);
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Deserialize)]
    struct SettingsFixture {
        theme: String,
        #[serde(default, deserialize_with = "deserialize_preferences_or_default")]
        keyboard: KeyboardPreferences,
    }

    #[test]
    fn legacy_and_malformed_preferences_recover_only_their_fields() {
        let old: SettingsFixture =
            serde_json::from_value(serde_json::json!({"theme":"light"})).unwrap();
        assert!(old.keyboard.enabled);
        assert_eq!(old.keyboard.shortcut, ToggleShortcut::default());
        for invalid in [
            serde_json::json!(null),
            serde_json::json!("bad"),
            serde_json::json!({"key":"Ctrl"}),
        ] {
            let settings: SettingsFixture=serde_json::from_value(serde_json::json!({"theme":"light","keyboard":{"enabled":false,"shortcut":invalid}})).unwrap();
            assert_eq!(settings.theme, "light");
            assert!(!settings.keyboard.enabled);
            assert_eq!(settings.keyboard.shortcut, ToggleShortcut::default());
        }
        let settings: KeyboardPreferences=serde_json::from_value(serde_json::json!({"enabled":"bad","shortcut":{"ctrl":false,"alt":true,"shift":false,"key":"z"}})).unwrap();
        assert!(settings.enabled);
        assert_eq!(shortcut_label(&settings.shortcut), "Alt+Z");
    }
    #[test]
    fn unsafe_or_reserved_chords_are_rejected() {
        for shortcut in [
            ToggleShortcut {
                ctrl: false,
                alt: false,
                shift: true,
                key: "Space".into(),
            },
            ToggleShortcut {
                alt: true,
                key: "F4".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "Q".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "F".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "V".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "Control".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "🙂".into(),
                ..Default::default()
            },
            ToggleShortcut {
                key: "F13".into(),
                ..Default::default()
            },
        ] {
            assert!(normalized_shortcut(&shortcut).is_err(), "{shortcut:?}");
        }
    }
    #[test]
    fn draft_apply_cancel_and_reset_never_commit_per_frame() {
        let saved = KeyboardPreferences {
            enabled: false,
            ..Default::default()
        };
        let mut state = KeyboardEditorState::new(saved.clone());
        state.draft.shortcut = ToggleShortcut {
            ctrl: false,
            alt: true,
            shift: false,
            key: "z".into(),
        };
        let candidate = state.pending().unwrap();
        assert_eq!(candidate.shortcut.key, "Z");
        assert_eq!(state.last_committed, saved);
        state.cancel();
        assert!(!state.dirty());
        assert!(state.pending().is_none());
        state.reset();
        assert!(state.dirty());
        assert_eq!(state.last_committed, saved);
        state.mark_applied(state.pending().unwrap());
        assert!(!state.dirty());
    }
    #[test]
    fn editor_without_input_does_not_emit_apply_or_change_committed_settings() {
        let ctx = egui::Context::default();
        let mut state = KeyboardEditorState::new(KeyboardPreferences::default());
        state.draft.enabled = false;
        let saved = state.last_committed.clone();
        for _ in 0..3 {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert_eq!(editor(ui, &mut state), KeyboardEditorAction::None);
                });
            });
        }
        assert_eq!(state.last_committed, saved);
        assert!(state.pending().is_some());
    }
    #[test]
    fn exact_chord_consumes_once_ignores_repeats_and_preserves_other_input() {
        let ctx = egui::Context::default();
        let modifiers = Modifiers {
            ctrl: true,
            shift: true,
            command: true,
            ..Default::default()
        };
        let key = |repeat| egui::Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        };
        let _ = ctx.run(
            egui::RawInput {
                events: vec![
                    key(false),
                    egui::Event::Text(" ".into()),
                    egui::Event::Text("x".into()),
                ],
                ..Default::default()
            },
            |ctx| {
                ctx.input_mut(|input| {
                    assert!(consume_toggle(input, &ToggleShortcut::default()));
                    assert!(!consume_toggle(input, &ToggleShortcut::default()));
                    assert!(input
                        .events
                        .iter()
                        .any(|event| matches!(event,egui::Event::Text(value) if value=="x")));
                    assert!(!input
                        .events
                        .iter()
                        .any(|event| matches!(event,egui::Event::Text(value) if value==" ")));
                });
            },
        );
        let _ = ctx.run(
            egui::RawInput {
                events: vec![key(true)],
                ..Default::default()
            },
            |ctx| {
                ctx.input_mut(|input| assert!(!consume_toggle(input, &ToggleShortcut::default())));
            },
        );
    }
}
