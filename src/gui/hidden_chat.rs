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

#[derive(Default)]
pub(super) struct Access {
    pub(super) granted: bool,
    dialog: bool,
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
        self.dialog = false;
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

    pub(super) fn open_hidden_pin_dialog(&mut self) {
        self.hidden_chat.dialog = true;
        self.hidden_chat.error = None;
    }

    pub(super) fn submit_hidden_pin(&mut self, ctx: &egui::Context, pin: Zeroizing<String>) {
        let state = &mut self.hidden_chat;
        if !self.is_logged_in || state.pending || !valid_pin(&pin) {
            return;
        }
        if state.retry_at.is_some_and(|until| until > Instant::now()) {
            state.error = Some("Chờ vài giây trước khi thử lại.");
            self.show_toast("Chờ vài giây trước khi thử mã PIN lại.");
            return;
        }
        let account = self.user_uin.clone();
        let verifier = self.settings.hidden_chat_pins.get(&account).cloned();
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
                let previous = self
                    .settings
                    .hidden_chat_pins
                    .insert(account.to_owned(), PinVerifier(verifier));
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
                if let Some((thread_id, is_group)) = self.hidden_chat.pending_hide.take() {
                    self.set_hidden_chat(thread_id, is_group, true);
                } else {
                    self.show_toast("Đã đặt mã PIN hội thoại ẩn.");
                }
            }
            PinResult::Checked(true) => {
                self.hidden_chat.dialog = false;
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
        let setup = !self.has_hidden_pin();
        let state = &mut self.hidden_chat;
        let mut open = true;
        let mut submitted = None;
        egui::Window::new(if setup {
            "Đặt mã PIN hội thoại ẩn"
        } else {
            "Hội thoại ẩn"
        })
        .id(Id::new("hidden_chat_pin"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label("Mã PIN gồm 4 chữ số.");
            let entry = ui.add_enabled(
                !state.pending,
                egui::TextEdit::singleline(&mut state.pin)
                    .password(true)
                    .char_limit(4)
                    .hint_text("Mã PIN"),
            );
            let mut enter = entry.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if setup {
                let confirmation = ui.add_enabled(
                    !state.pending,
                    egui::TextEdit::singleline(&mut state.confirm)
                        .password(true)
                        .char_limit(4)
                        .hint_text("Xác nhận mã PIN"),
                );
                enter =
                    confirmation.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            }
            if let Some(error) = state.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            let label = if setup {
                "Lưu mã PIN"
            } else {
                "Mở danh sách ẩn"
            };
            if ui
                .add_enabled(!state.pending, egui::Button::new(label))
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
        });
        if !open || ctx.input(|input| input.key_pressed(Key::Escape)) {
            state.lock();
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
}
