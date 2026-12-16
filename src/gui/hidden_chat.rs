//! Local access gate for Zalo's hidden conversation list.
use super::*;
use ctdozlite_security::Verifier;
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct PinVerifier(Verifier);

impl std::fmt::Debug for PinVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<hidden-chat PIN verifier>")
    }
}

pub enum PinResult {
    Created(Verifier),
    Checked(bool),
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DialogMode {
    #[default]
    Default,
    Change,
}

#[derive(Default)]
pub(super) struct Access {
    pub(super) granted: bool,
    pub(super) confirm_remove_pin: bool,
    dialog: bool,
    mode: DialogMode,
    pin: String,
    confirm: String,
    request: u64,
    pending: bool,
    pending_hide: Option<(String, bool)>,
    failures: u8,
    retry_at: Option<Instant>,
    error: Option<&'static str>,
}

impl Access {
    pub(super) fn lock(&mut self) {
        self.granted = false;
        self.confirm_remove_pin = false;
        self.dialog = false;
        self.mode = DialogMode::Default;
        self.request = self.request.wrapping_add(1);
        self.pending = false;
        self.pending_hide = None;
        self.pin.zeroize();
        self.confirm.zeroize();
        self.error = None;
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        self.pin.zeroize();
        self.confirm.zeroize();
    }
}

pub(super) fn valid_pin(pin: &str) -> bool {
    pin.len() == 4 && pin.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn visible(hidden: bool, unlocked: bool) -> bool {
    hidden == unlocked
}

impl ZaloGuiApp {
    pub(super) fn lock_hidden_chats(&mut self) {
        let viewing_hidden = self
            .threads
            .get(self.selected_thread_index)
            .is_some_and(|thread| self.is_thread_hidden(thread));
        self.hidden_chat.lock();
        if viewing_hidden {
            self.image_viewer = None;
            self.release_viewer_images();
            if let Some(player) = self.video_player.take() {
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::StopVideo {
                        generation: player.generation,
                    });
                }
            }
            self.doc_preview = Default::default();
            self.contact_card_picker = None;
            self.schedule_modal_open = false;
            self.schedule_time = None;
            self.schedule_editing_id = None;
            self.schedule_text.clear();
            self.message_details = None;
            self.reactions_dialog = None;
            self.forward_msg = None;
            self.forward_more.clear();
        }
    }

    pub(super) fn has_hidden_pin(&self) -> bool {
        self.settings.hidden_chat_pins.contains_key(&self.user_uin)
    }

    pub(super) fn is_thread_hidden(&self, thread: &Thread) -> bool {
        thread.presentation.hidden
            || self.settings.hidden_threads.contains(&thread.id)
            || self
                .settings
                .hidden_chat_threads
                .get(&self.user_uin)
                .is_some_and(|ids| ids.contains(&thread.id))
    }

    pub(super) fn hidden_thread_count(&self) -> usize {
        self.threads
            .iter()
            .filter(|thread| self.is_thread_hidden(thread))
            .count()
    }

    pub(super) fn open_hidden_pin_dialog(&mut self) {
        self.hidden_chat.dialog = true;
        self.hidden_chat.mode = DialogMode::Default;
        self.hidden_chat.error = None;
    }

    pub(super) fn open_change_hidden_pin_dialog(&mut self) {
        self.hidden_chat.dialog = true;
        self.hidden_chat.mode = DialogMode::Change;
        self.hidden_chat.pin.zeroize();
        self.hidden_chat.confirm.zeroize();
        self.hidden_chat.error = None;
    }

    pub(super) fn unhide_all_chats(&mut self) -> usize {
        let mut unhidden: Vec<(String, bool)> = Vec::new();
        for thread in &mut self.threads {
            let is_hidden = thread.presentation.hidden
                || self.settings.hidden_threads.contains(&thread.id)
                || self
                    .settings
                    .hidden_chat_threads
                    .get(&self.user_uin)
                    .is_some_and(|ids| ids.contains(&thread.id));
            if is_hidden {
                thread.presentation.hidden = false;
                unhidden.push((thread.id.clone(), thread.is_group));
            }
        }
        let had_account_hidden = self
            .settings
            .hidden_chat_threads
            .remove(&self.user_uin)
            .is_some_and(|ids| !ids.is_empty());
        let had_legacy_hidden = !self.settings.hidden_threads.is_empty();
        self.settings.hidden_threads.clear();
        let count = unhidden.len();
        if count > 0 || had_account_hidden || had_legacy_hidden {
            self.settings.save();
            self.persist_threads_async();
            if let Some(tx) = WORKER_TX.get() {
                for (thread_id, is_group) in unhidden {
                    let _ = tx.send(WorkerCmd::HideThread {
                        thread_id,
                        is_group,
                        hide: false,
                    });
                }
            }
            if self.hidden_chat.granted {
                self.lock_hidden_chats();
            }
            if count > 0 {
                self.show_toast(format!("Đã bỏ ẩn {count} hội thoại."));
            } else {
                self.show_toast("Đã bỏ ẩn tất cả hội thoại.");
            }
        }
        count
    }

    pub(super) fn remove_hidden_pin(&mut self) {
        self.settings.hidden_chat_pins.remove(&self.user_uin);
        self.settings.hidden_chat_pin_enabled = false;
        self.hidden_chat.confirm_remove_pin = false;
        let _ = self.unhide_all_chats();
        self.settings.save();
        self.lock_hidden_chats();
        self.show_toast("Đã xóa mã PIN và bỏ ẩn tất cả hội thoại.");
    }

    pub(super) fn submit_hidden_pin(&mut self, ctx: &egui::Context, pin: Zeroizing<String>) {
        let state = &mut self.hidden_chat;
        if !self.is_logged_in || state.pending || !valid_pin(&pin) {
            return;
        }
        let creating = state.mode == DialogMode::Change
            || !self.settings.hidden_chat_pins.contains_key(&self.user_uin);
        if !creating && state.retry_at.is_some_and(|until| until > Instant::now()) {
            state.error = Some("Chờ vài giây trước khi thử lại.");
            self.show_toast("Chờ vài giây trước khi thử mã PIN lại.");
            return;
        }
        let account = self.user_uin.clone();
        let verifier = if creating {
            None
        } else {
            self.settings.hidden_chat_pins.get(&account).cloned()
        };
        state.request = state.request.wrapping_add(1);
        let request = state.request;
        state.pending = true;
        state.error = None;
        let tx = self.event_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match verifier {
                Some(verifier) => verifier
                    .0
                    .verify_hidden_chat(&pin)
                    .map(PinResult::Checked)
                    .unwrap_or(PinResult::Failed),
                None => Verifier::create_hidden_chat(&pin)
                    .map(PinResult::Created)
                    .unwrap_or(PinResult::Failed),
            };
            if tx
                .send(GuiEvent::HiddenChatPinChecked {
                    account,
                    request,
                    result,
                })
                .is_ok()
            {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn complete_hidden_chat_pin(
        &mut self,
        account: &str,
        request: u64,
        result: PinResult,
    ) {
        if account != self.user_uin
            || !self.hidden_chat.pending
            || self.hidden_chat.request != request
        {
            return;
        }
        self.hidden_chat.pending = false;
        self.hidden_chat.pin.zeroize();
        self.hidden_chat.confirm.zeroize();
        match result {
            PinResult::Created(verifier) => {
                let was_change = self.hidden_chat.mode == DialogMode::Change;
                let previous = self
                    .settings
                    .hidden_chat_pins
                    .insert(account.to_owned(), PinVerifier(verifier));
                self.settings.hidden_chat_pin_enabled = true;
                if !self.settings.save() {
                    self.settings.hidden_chat_pins.remove(account);
                    if let Some(previous) = previous {
                        self.settings
                            .hidden_chat_pins
                            .insert(account.to_owned(), previous);
                    }
                    self.hidden_chat.error = Some("Chưa lưu được mã PIN. Hãy thử lại.");
                    return;
                }
                self.hidden_chat.dialog = false;
                self.hidden_chat.mode = DialogMode::Default;
                if let Some((thread_id, is_group)) = self.hidden_chat.pending_hide.take() {
                    self.set_hidden_chat(thread_id, is_group, true);
                } else if was_change {
                    self.show_toast("Đã đổi mã PIN hội thoại ẩn.");
                } else {
                    self.show_toast("Đã đặt mã PIN hội thoại ẩn.");
                }
            }
            PinResult::Checked(true) => {
                self.hidden_chat.dialog = false;
                self.hidden_chat.mode = DialogMode::Default;
                self.hidden_chat.granted = true;
                self.hidden_chat.failures = 0;
                self.hidden_chat.retry_at = None;
                self.search_query.clear();
            }
            PinResult::Checked(false) => {
                self.hidden_chat.failures = self.hidden_chat.failures.saturating_add(1);
                let delay = 1_u64 << self.hidden_chat.failures.min(5);
                self.hidden_chat.retry_at = Some(Instant::now() + Duration::from_secs(delay));
                self.hidden_chat.error = Some("Mã PIN không đúng.");
                self.show_toast("Mã PIN không đúng.");
            }
            PinResult::Failed => self.hidden_chat.error = Some("Chưa xác minh được mã PIN."),
        }
    }

    pub(super) fn set_hidden_chat(&mut self, thread_id: String, is_group: bool, hide: bool) {
        if hide && !self.has_hidden_pin() {
            self.hidden_chat.pending_hide = Some((thread_id, is_group));
            self.open_hidden_pin_dialog();
            return;
        }
        if !hide && !self.hidden_chat.granted {
            return;
        }
        let threads = self
            .settings
            .hidden_chat_threads
            .entry(self.user_uin.clone())
            .or_default();
        let was_hidden = threads.contains(&thread_id);
        let was_legacy = self.settings.hidden_threads.contains(&thread_id);
        if hide {
            threads.insert(thread_id.clone());
        } else {
            threads.remove(&thread_id);
            self.settings.hidden_threads.remove(&thread_id);
        }
        if !self.settings.save() {
            let threads = self
                .settings
                .hidden_chat_threads
                .entry(self.user_uin.clone())
                .or_default();
            if was_hidden {
                threads.insert(thread_id.clone());
            } else {
                threads.remove(&thread_id);
            }
            if was_legacy {
                self.settings.hidden_threads.insert(thread_id);
            }
            self.show_toast("Chưa lưu được trạng thái hội thoại.");
            return;
        }
        if let Some(thread) = self
            .threads
            .iter_mut()
            .find(|thread| thread.id == thread_id)
        {
            thread.presentation.hidden = hide;
        }
        if hide {
            self.unread_counts.remove(&thread_id);
            self.lock_hidden_chats();
            self.show_toast("Đã ẩn trò chuyện. Nhập mã PIN vào ô tìm kiếm để xem lại.");
        } else {
            self.show_toast("Đã bỏ ẩn trò chuyện.");
        }
        self.persist_threads_async();
        if let Some(tx) = WORKER_TX.get() {
            let _ = tx.send(WorkerCmd::HideThread {
                thread_id,
                is_group,
                hide,
            });
        }
    }

    pub(super) fn render_hidden_pin_dialog(&mut self, ctx: &egui::Context) {
        if !self.hidden_chat.dialog {
            return;
        }
        let pal = self.cached_palette;
        let is_change = self.hidden_chat.mode == DialogMode::Change;
        let setup = is_change || !self.has_hidden_pin();
        let mut mask_pin = self.settings.mask_hidden_pin;
        let mut mask_changed = false;
        let state = &mut self.hidden_chat;
        let mut open = true;
        let mut cancelled = false;
        let mut submitted = None;

        // Subtle modal backdrop so the PIN dialog has clear focus and contrast.
        egui::Area::new(Id::new("hidden_chat_pin_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(ctx.screen_rect().min)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.allocate_rect(rect, Sense::click());
                ui.painter()
                    .rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(130));
            });

        egui::Window::new(if is_change {
            "Đổi mã PIN hội thoại ẩn"
        } else if setup {
            "Đặt mã PIN hội thoại ẩn"
        } else {
            "Mở khóa hội thoại ẩn"
        })
        .id(Id::new("hidden_chat_pin"))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(360.0)
        .min_width(360.0)
        .max_width(360.0)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(pal.bg_elevated)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(20.0)),
        )
        .open(&mut open)
        .show(ctx, |ui| {
            ui.visuals_mut().override_text_color = Some(pal.text_primary);
            ui.set_width(320.0);

            ui.horizontal(|ui| {
                ui.label(icons::mixed_label(
                    ui,
                    RichText::new(lucide::LOCK).size(18.0).color(pal.primary),
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if is_change {
                        "Nhập mã PIN 4 chữ số mới để thay thế mã PIN hiện tại."
                    } else if setup {
                        "Tạo mã PIN gồm 4 chữ số để bảo vệ hội thoại ẩn."
                    } else {
                        "Nhập mã PIN 4 chữ số để xem danh sách hội thoại ẩn."
                    })
                    .size(12.6)
                    .color(pal.text_secondary),
                );
            });
            ui.add_space(12.0);

            ui.label(
                RichText::new("Mã PIN (4 chữ số)")
                    .size(12.2)
                    .color(pal.text_primary)
                    .strong(),
            );
            ui.add_space(4.0);
            let entry = ui.add_enabled(
                !state.pending,
                egui::TextEdit::singleline(&mut state.pin)
                    .id(Id::new("hidden_chat_pin_input"))
                    .password(mask_pin)
                    .char_limit(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Nhập 4 chữ số, ví dụ 1234"),
            );
            state.pin.retain(|c| c.is_ascii_digit());

            let enter_pressed = ui.input(|input| input.key_pressed(Key::Enter));
            let mut enter = (entry.has_focus() || entry.lost_focus()) && enter_pressed;

            if setup {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Xác nhận mã PIN")
                        .size(12.2)
                        .color(pal.text_primary)
                        .strong(),
                );
                ui.add_space(4.0);
                let confirmation = ui.add_enabled(
                    !state.pending,
                    egui::TextEdit::singleline(&mut state.confirm)
                        .id(Id::new("hidden_chat_pin_confirm"))
                        .password(mask_pin)
                        .char_limit(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Nhập lại 4 chữ số"),
                );
                state.confirm.retain(|c| c.is_ascii_digit());
                enter = enter
                    || ((confirmation.has_focus() || confirmation.lost_focus()) && enter_pressed);
            }

            ui.add_space(10.0);
            if ui
                .checkbox(&mut mask_pin, "Ẩn chữ số mã PIN (••••)")
                .on_hover_text("Mặc định hiển thị 4 chữ số để dễ kiểm tra; bật để che thành ••••")
                .changed()
            {
                mask_changed = true;
            }

            if let Some(error) = state.error {
                ui.add_space(8.0);
                ui.colored_label(pal.danger, error);
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);

            let label = if state.pending {
                "Đang xử lý…"
            } else if setup {
                "Lưu mã PIN"
            } else {
                "Mở danh sách ẩn"
            };
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let primary_btn = egui::Button::new(
                        RichText::new(label)
                            .size(12.5)
                            .color(pal.accent_ink())
                            .strong(),
                    )
                    .fill(pal.primary)
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(124.0, 32.0));
                    if ui
                        .add_enabled(!state.pending, primary_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                        || (enter && !state.pending)
                    {
                        if !valid_pin(&state.pin) {
                            state.error = Some("Nhập đúng 4 chữ số.");
                        } else if setup && state.pin.as_str() != state.confirm.as_str() {
                            state.error = Some("Hai mã PIN chưa khớp.");
                        } else {
                            submitted = Some(Zeroizing::new(std::mem::take(&mut state.pin)));
                            state.confirm.zeroize();
                        }
                    }

                    let cancel_btn = egui::Button::new(
                        RichText::new("Hủy").size(12.2).color(pal.text_secondary),
                    )
                    .fill(pal.bg_input)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(72.0, 32.0));
                    if ui
                        .add_enabled(!state.pending, cancel_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        cancelled = true;
                    }
                });
            });
        });

        if mask_changed {
            self.settings.mask_hidden_pin = mask_pin;
            self.settings.save();
        }
        if !open || cancelled || ctx.input(|input| input.key_pressed(Key::Escape)) {
            self.hidden_chat.lock();
        } else if let Some(pin) = submitted {
            self.submit_hidden_pin(ctx, pin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hidden_threads_are_shown_in_the_unlocked_list() {
        assert!(visible(false, false));
        assert!(!visible(true, false));
        assert!(!visible(false, true));
        assert!(visible(true, true));
    }

    #[test]
    fn four_digit_pin_support_keeps_the_app_lock_policy() {
        let verifier = Verifier::create_hidden_chat("1042").unwrap();
        assert!(verifier.verify_hidden_chat("1042").unwrap());
        assert!(!verifier.verify_hidden_chat("1043").unwrap());
        assert!(verifier.verify("1042").is_err());
        assert!(!valid_pin("١٠٤٢"));
    }

    #[test]
    fn hidden_pin_is_unmasked_by_default() {
        let defaults = AppSettings::default();
        assert!(
            !defaults.mask_hidden_pin,
            "first 4 PIN digits must not be masked by default"
        );
    }

    #[test]
    fn remove_hidden_pin_clears_verifier_and_unhides_conversations() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.user_uin = "900012345678901234".into();
        let verifier = Verifier::create_hidden_chat("1234").unwrap();
        app.settings
            .hidden_chat_pins
            .insert(app.user_uin.clone(), PinVerifier(verifier));
        app.settings
            .hidden_chat_threads
            .entry(app.user_uin.clone())
            .or_default()
            .insert("thread_secret".into());
        let mut hidden_thread = Thread {
            id: "thread_secret".into(),
            name: "Nhóm bí mật".into(),
            is_group: true,
            ..Default::default()
        };
        hidden_thread.presentation.hidden = true;
        app.threads.push(hidden_thread);
        assert!(app.has_hidden_pin());
        assert_eq!(app.hidden_thread_count(), 1);

        app.remove_hidden_pin();
        assert!(!app.has_hidden_pin());
        assert!(!app.settings.hidden_chat_pin_enabled);
        assert_eq!(app.hidden_thread_count(), 0);
        assert!(!app.threads[0].presentation.hidden);
    }

    #[test]
    fn unhide_all_chats_restores_hidden_threads_while_keeping_pin() {
        let ctx = egui::Context::default();
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.user_uin = "900012345678901234".into();
        let verifier = Verifier::create_hidden_chat("1234").unwrap();
        app.settings
            .hidden_chat_pins
            .insert(app.user_uin.clone(), PinVerifier(verifier));
        app.settings
            .hidden_chat_threads
            .entry(app.user_uin.clone())
            .or_default()
            .insert("thread_secret".into());
        let mut hidden_thread = Thread {
            id: "thread_secret".into(),
            name: "Nhóm bí mật".into(),
            is_group: true,
            ..Default::default()
        };
        hidden_thread.presentation.hidden = true;
        app.threads.push(hidden_thread);

        let restored = app.unhide_all_chats();
        assert_eq!(restored, 1);
        assert!(app.has_hidden_pin(), "unhiding conversations keeps the PIN");
        assert_eq!(app.hidden_thread_count(), 0);
        assert!(!app.threads[0].presentation.hidden);
    }
}
