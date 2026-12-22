//! Windows app-lock UI and scoped worker ownership; no disk or KDF work in a frame.
use super::*;
use crate::app_lock::{Action, Client, Phase, View};
use ctdozlite_security::Policy;
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Editor {
    Configure,
    Disable,
}
pub(super) struct State {
    client: Client,
    #[cfg(test)]
    _fixture: Option<tests::Fixture>,
    view: View,
    sequence: u64,
    pending: bool,
    private_title_applied: bool,
    attempt_pending: bool,
    last_activity: Instant,
    retry_until: Instant,
    editor: Option<Editor>,
    current: Zeroizing<String>,
    new: Zeroizing<String>,
    confirm: Zeroizing<String>,
    unlock: Zeroizing<String>,
    policy: Policy,
    message: String,
}
impl State {
    pub(super) fn start(ctx: egui::Context) -> Self {
        Self::with_client(Client::start(ctx))
    }
    fn with_client(client: Client) -> Self {
        crate::app_lock::block_notifications(true);
        let mut state = Self {
            client,
            #[cfg(test)]
            _fixture: None,
            view: View {
                phase: Phase::Loading,
                policy: Policy::default(),
                retry_seconds: 0,
                message: "Đang mở kho PIN…",
            },
            sequence: 0,
            pending: false,
            private_title_applied: false,
            attempt_pending: false,
            last_activity: Instant::now(),
            retry_until: Instant::now(),
            editor: None,
            current: Zeroizing::new(String::new()),
            new: Zeroizing::new(String::new()),
            confirm: Zeroizing::new(String::new()),
            unlock: Zeroizing::new(String::new()),
            policy: Policy::default(),
            message: String::new(),
        };
        state.send(Action::Reload, false);
        state
    }
    pub(super) fn cancel_editor(&mut self) {
        if self.editor.is_some() {
            self.wipe();
            self.editor = None;
            self.message.clear();
        }
    }
    fn wipe(&mut self) {
        self.current.zeroize();
        self.new.zeroize();
        self.confirm.zeroize();
        self.unlock.zeroize();
    }
    fn send(&mut self, action: Action, attempt: bool) {
        if self.pending {
            self.message = "Đang xử lý thao tác trước.".into();
            return;
        }
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.view.phase = Phase::Fault;
            crate::app_lock::block_notifications(true);
            return;
        };
        self.sequence = sequence;
        if self.client.send(self.sequence, action) {
            self.pending = true;
            self.attempt_pending = attempt;
            self.message.clear();
            if attempt {
                // Hide immediately, including first setup while its protected write is pending.
                self.view.phase = Phase::Locked;
                crate::app_lock::block_notifications(true);
            }
        } else {
            self.view.phase = Phase::Fault;
            self.message = "Không mở được bộ xử lý PIN. Nội dung vẫn khóa.".into();
            crate::app_lock::block_notifications(true);
        }
    }
    pub(super) fn lock(&mut self) {
        if matches!(
            self.view.phase,
            Phase::Disabled | Phase::Loading | Phase::Fault
        ) {
            return;
        }
        if self.view.phase == Phase::Locked && !self.attempt_pending {
            return;
        }
        self.wipe();
        self.editor = None;
        self.view.phase = Phase::Locked;
        self.view.message = "Ứng dụng đã khóa.";
        crate::app_lock::block_notifications(true);
        // A newer sequence invalidates a PIN completion that was already queued.
        self.pending = false;
        self.attempt_pending = false;
        self.send(Action::Lock, false);
    }
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|input| {
            input
                .raw
                .viewports
                .values()
                .any(|viewport| viewport.focused == Some(true))
        });
        loop {
            let event = match self.client.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.wipe();
                    self.pending = false;
                    self.attempt_pending = false;
                    self.editor = None;
                    self.view.phase = Phase::Fault;
                    self.view.message = "Bộ xử lý PIN đã dừng. Hãy mở lại ứng dụng.";
                    break;
                }
            };
            if event.id != self.sequence {
                continue;
            }
            self.pending = false;
            self.attempt_pending = false;
            self.wipe();
            self.view = event.view;
            self.policy = self.view.policy;
            self.retry_until =
                Instant::now() + Duration::from_secs(self.view.retry_seconds.min(300));
            if self.view.phase == Phase::Unlocked {
                self.last_activity = Instant::now();
                if self.view.policy.lock_on_blur && !focused {
                    self.lock();
                }
            }
            if self.view.blocked() {
                self.editor = None;
            }
        }
        if self.view.phase == Phase::Unlocked
            && self
                .view
                .policy
                .should_lock(self.last_activity.elapsed().as_secs(), focused)
        {
            self.lock();
        }
        if self.attempt_pending
            && self.view.phase == Phase::Locked
            && self.view.policy.lock_on_blur
            && !focused
        {
            self.lock();
        }
        let activity = ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Ime(_)
                        | egui::Event::MouseWheel { .. }
                        | egui::Event::Touch { .. }
                )
            })
        });
        if activity && self.view.phase == Phase::Unlocked {
            self.last_activity = Instant::now();
        }
        if ctx.input(|input| input.modifiers.ctrl && input.key_pressed(Key::L)) {
            self.lock();
        }
        if !self.view.blocked() {
            self.private_title_applied = false;
        }
        crate::app_lock::block_notifications(self.view.blocked());
        if self.view.phase == Phase::Unlocked {
            // Idle expiry must wake the app even with no input or network events.
            // The policy and the expiry-before-input check above remain authoritative.
            let delay = Duration::from_secs(self.view.policy.idle_seconds)
                .saturating_sub(self.last_activity.elapsed());
            ctx.request_repaint_after(delay);
        }
    }
    pub(super) fn hide_title(&mut self, ctx: &egui::Context) {
        // A viewport command itself schedules a repaint, so emit only on entry.
        if !self.private_title_applied {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(crate::APP_DISPLAY_NAME.into()));
            self.private_title_applied = true;
        }
    }
    pub(super) fn blocked(&self) -> bool {
        self.view.blocked()
    }
    pub(super) fn minimize(&mut self) {
        if self.view.policy.lock_on_blur {
            self.lock();
        }
    }
    fn pin_field(ui: &mut egui::Ui, label: &str, value: &mut String, id: &str) {
        ui.label(label);
        let output = egui::TextEdit::singleline(value)
            .id_source(id)
            .password(true)
            .char_limit(12)
            .desired_width(250.0)
            .show(ui);
        let mut state = output.state;
        state.clear_undoer();
        state.store(ui.ctx(), output.response.id);
    }
    fn retry_seconds(&self) -> u64 {
        let remaining = self.retry_until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            0
        } else {
            remaining.as_secs() + 1
        }
    }
    fn submit_unlock(&mut self) {
        if self.pending || self.retry_seconds() > 0 {
            return;
        }
        let pin = Zeroizing::new(std::mem::take(&mut *self.unlock));
        self.send(Action::Unlock(pin), true);
    }
    pub(super) fn render_gate(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        self.hide_title(ctx);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.bg_chat_canvas)).show(ctx,|ui|{
            ui.horizontal(|ui|{
                ui.strong("Zalite • Khóa ứng dụng");
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.button("Ẩn cửa sổ").clicked(){self.lock();background::hide_app(ctx);}});
            });
            ui.add_space((ui.available_height()*0.18).max(20.0));
            ui.vertical_centered(|ui|{
                ui.heading(if self.view.phase==Phase::Loading{"Đang mở kho bảo vệ…"}else{"Nội dung đang khóa"});
                ui.add_space(14.0);ui.label(self.view.message);
                if !self.message.is_empty(){ui.label(&self.message);}
                if self.view.phase==Phase::Fault {
                    if ui.add_enabled(!self.pending,egui::Button::new("Thử đọc lại kho PIN")).clicked(){self.send(Action::Reload,false);}
                }else if self.view.phase==Phase::Locked {
                    ui.add_space(10.0);
                    let output=egui::TextEdit::singleline(&mut *self.unlock).id_source("app-unlock-pin").password(true).interactive(!self.pending).char_limit(12).hint_text("PIN 6–12 chữ số").desired_width(250.0).show(ui);
                    let response=output.response;let mut state=output.state;state.clear_undoer();state.store(ui.ctx(),response.id);
                    let wait=self.retry_seconds();
                    if wait>0{ui.label(format!("Thử lại sau {wait} giây"));ctx.request_repaint_after(Duration::from_millis(500));}
                    let enter=response.lost_focus()&&ui.input(|input|input.key_pressed(Key::Enter));
                    if ui.add_enabled(!self.pending&&wait==0,egui::Button::new("Mở khóa")).clicked()||enter{self.submit_unlock();}
                }
                if self.pending{ui.label("Đang kiểm tra trên máy…");}
                ui.add_space(16.0);ui.label("Khóa giao diện này không mã hóa lịch sử chat hoặc dừng cuộc gọi/tác vụ đã chạy.");
            });
        });
    }
    pub(super) fn settings(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        ui.label(
            RichText::new("Khóa ứng dụng bằng PIN")
                .strong()
                .color(pal.text_primary),
        );
        ui.label("Tự khóa khi mở lại, hết thời gian chờ; Ctrl+L để khóa ngay. PIN không thay thế mã hóa dữ liệu hoặc quyền tài khoản Windows.");
        ui.label(if self.view.phase == Phase::Disabled {
            "Trạng thái: chưa bật"
        } else {
            "Trạng thái: đã bật"
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.pending,
                    egui::Button::new(if self.view.phase == Phase::Disabled {
                        "Đặt PIN"
                    } else {
                        "Đổi PIN / tự khóa"
                    }),
                )
                .clicked()
            {
                self.wipe();
                self.editor = Some(Editor::Configure);
                self.policy = self.view.policy;
            }
            if self.view.phase == Phase::Unlocked {
                if ui.button("Khóa ngay").clicked() {
                    self.lock();
                }
                if ui
                    .add_enabled(!self.pending, egui::Button::new("Tắt PIN…"))
                    .clicked()
                {
                    self.wipe();
                    self.editor = Some(Editor::Disable);
                }
            }
        });
        if let Some(editor) = self.editor {
            ui.add_enabled_ui(!self.pending, |ui| {
                if self.view.phase != Phase::Disabled {
                    Self::pin_field(ui, "PIN hiện tại", &mut self.current, "lock-current");
                }
                if editor == Editor::Configure {
                    Self::pin_field(ui, "PIN mới", &mut self.new, "lock-new");
                    Self::pin_field(ui, "Nhập lại PIN mới", &mut self.confirm, "lock-confirm");
                    egui::ComboBox::from_id_salt("lock-idle-policy")
                        .selected_text(format!(
                            "Tự khóa sau {} phút",
                            self.policy.idle_seconds / 60
                        ))
                        .show_ui(ui, |ui| {
                            for minutes in [1, 5, 15, 30, 60] {
                                ui.selectable_value(
                                    &mut self.policy.idle_seconds,
                                    minutes * 60,
                                    format!("{minutes} phút"),
                                );
                            }
                        });
                    ui.checkbox(
                        &mut self.policy.lock_on_blur,
                        "Khóa khi chuyển sang ứng dụng khác",
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(if editor == Editor::Configure {
                            "Lưu PIN và khóa"
                        } else {
                            "Xác nhận tắt PIN"
                        })
                        .clicked()
                    {
                        if editor == Editor::Configure
                            && !ctdozlite_security::matching_pins(&self.new, &self.confirm)
                        {
                            self.message =
                                "PIN mới cần 6–12 chữ số và phải trùng khớp xác nhận.".into();
                        } else {
                            let current = Zeroizing::new(std::mem::take(&mut *self.current));
                            let action = if editor == Editor::Configure {
                                Action::Configure {
                                    current,
                                    new: Zeroizing::new(std::mem::take(&mut *self.new)),
                                    policy: self.policy,
                                }
                            } else {
                                Action::Disable(current)
                            };
                            self.wipe();
                            self.editor = None;
                            self.send(action, true);
                        }
                    }
                    if ui.button("Hủy").clicked() {
                        self.wipe();
                        self.editor = None;
                        self.message.clear();
                    }
                });
            });
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if self.pending {
            ui.label("Đang lưu kho PIN được Windows bảo vệ…");
        }
        ui.add_space(12.0);
    }
}

impl ZaloGuiApp {
    pub(super) fn render_app_lock_settings(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        self.app_lock.settings(ui, pal);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(super) struct Fixture(std::path::PathBuf);

    pub(in crate::gui) fn isolated_gate() -> State {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        state._fixture = Some(fixture);
        state
    }
    impl Fixture {
        fn new() -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root =
                std::env::temp_dir().join(format!("zalite-lock-ui-{}-{nonce}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn state(&self) -> State {
            State::with_client(Client::for_test(self.0.clone()))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if let (Ok(root), Ok(base)) =
                (self.0.canonicalize(), std::env::temp_dir().canonicalize())
            {
                if root.parent() == Some(base.as_path())
                    && root
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .starts_with("zalite-lock-ui-")
                {
                    // Only the canonical per-test directory is eligible for cleanup.
                    let _ = std::fs::remove_dir_all(root);
                }
            }
        }
    }
    fn frame(
        ctx: &egui::Context,
        state: &mut State,
        focused: bool,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut input = egui::RawInput::default();
        input.focused = focused;
        input.events = events;
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1020.0, 700.0)));
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .focused = Some(focused);
        ctx.run(input, |ctx| {
            state.tick(ctx);
            if state.blocked() {
                state.render_gate(ctx, &ThemePalette::light());
            }
        })
    }
    fn settle(ctx: &egui::Context, state: &mut State, focused: bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while state.pending {
            frame(ctx, state, focused, vec![]);
            assert!(Instant::now() < deadline, "PIN worker timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn setup(ctx: &egui::Context, state: &mut State) {
        settle(ctx, state, true);
        assert_eq!(state.view.phase, Phase::Disabled);
        state.send(
            Action::Configure {
                current: Zeroizing::new(String::new()),
                new: Zeroizing::new("246810".into()),
                policy: Policy::default(),
            },
            true,
        );
        assert!(
            state.blocked(),
            "First setup must hide before its disk operation completes"
        );
        settle(ctx, state, true);
        assert_eq!(state.view.phase, Phase::Locked);
    }
    #[test]
    fn late_unlock_is_discarded_after_a_newer_lock_and_blur() {
        let fixture = Fixture::new();
        let ctx = egui::Context::default();
        let mut state = fixture.state();
        setup(&ctx, &mut state);
        *state.unlock = "246810".into();
        state.submit_unlock();
        let attempted = state.sequence;
        state.lock();
        assert!(state.sequence > attempted);
        assert!(state.unlock.is_empty());
        settle(&ctx, &mut state, false);
        assert_eq!(state.view.phase, Phase::Locked);
        assert!(state.blocked());
    }
    #[test]
    fn expired_idle_locks_before_the_first_input_after_suspension() {
        let fixture = Fixture::new();
        let ctx = egui::Context::default();
        let mut state = fixture.state();
        setup(&ctx, &mut state);
        *state.unlock = "246810".into();
        state.submit_unlock();
        settle(&ctx, &mut state, true);
        assert_eq!(state.view.phase, Phase::Unlocked);
        state.last_activity = Instant::now() - Duration::from_secs(301);
        frame(
            &ctx,
            &mut state,
            true,
            vec![egui::Event::Text("new activity after expiry".into())],
        );
        assert!(state.blocked());
        settle(&ctx, &mut state, true);
        assert_eq!(state.view.phase, Phase::Locked);
    }
    #[test]
    fn idle_locked_frames_do_not_reissue_native_title_commands() {
        let fixture = Fixture::new();
        let ctx = egui::Context::default();
        let mut state = fixture.state();
        settle(&ctx, &mut state, true);
        state.view.phase = Phase::Locked;
        for expected in [1, 0, 0] {
            let output = frame(&ctx, &mut state, true, vec![]);
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert_eq!(
                commands
                    .iter()
                    .filter(|cmd| matches!(cmd, egui::ViewportCommand::Title(_)))
                    .count(),
                expected
            );
        }
    }
    #[test]
    fn password_render_masks_pin_and_editor_navigation_wipes_its_buffers() {
        let fixture = Fixture::new();
        let ctx = egui::Context::default();
        let mut state = fixture.state();
        settle(&ctx, &mut state, true);
        state.view.phase = Phase::Locked;
        *state.unlock = "246810".into();
        let output = frame(&ctx, &mut state, true, vec![]);
        fn text(shape: &egui::Shape, all: &mut String) {
            match shape {
                egui::Shape::Text(value) => all.push_str(value.galley.text()),
                egui::Shape::Vec(children) => {
                    for child in children {
                        text(child, all)
                    }
                }
                _ => {}
            }
        }
        let mut rendered = String::new();
        for shape in &output.shapes {
            text(&shape.shape, &mut rendered);
        }
        assert!(rendered.contains("Nội dung đang khóa"));
        assert!(!rendered.contains("246810"));
        assert!(output.platform_output.copied_text.is_empty());
        state.editor = Some(Editor::Configure);
        *state.current = "753951".into();
        *state.new = "135790".into();
        *state.confirm = "135790".into();
        state.cancel_editor();
        assert!(
            state.current.is_empty()
                && state.new.is_empty()
                && state.confirm.is_empty()
                && state.unlock.is_empty()
        );
    }
}
