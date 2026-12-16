//! Self-profile editor state and UI; all account I/O belongs to the worker.
use chrono::{NaiveDate, Utc};
use eframe::egui::{self, Color32, RichText};

use super::ThemePalette;
use crate::profile::{EditableSelfProfile, ProfileDraft};

/// Editable values and in-flight ownership, independent of the network worker.
#[derive(Default)]
pub(super) struct ProfileEditorState {
    pub open: bool,
    pub owner_uid: String,
    pub request_id: u64,
    pub snapshot: Option<EditableSelfProfile>,
    pub draft: ProfileDraft,
    pub loading: bool,
    pub saving: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub local_name: String,
    pub local_name_error: Option<String>,
    preserve_draft_on_load: bool,
    needs_reload: bool,
    reload_after_ack: bool,
}

impl ProfileEditorState {
    /// Begin an explicit read. A same-owner manual reload preserves unsaved edits;
    /// reopening or refreshing after a saved-but-not-refreshed result adopts server values.
    pub fn begin_load(&mut self, owner: String) {
        let same_editor = self.open && self.owner_uid == owner;
        self.preserve_draft_on_load = same_editor
            && !self.reload_after_ack
            && self
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| self.draft != snapshot.draft());
        if !same_editor {
            self.snapshot = None;
            self.draft = ProfileDraft::default();
        }
        self.open = true;
        self.owner_uid = owner;
        self.request_id = self.request_id.wrapping_add(1);
        self.loading = true;
        self.saving = false;
        self.error = None;
        self.notice = None;
    }

    fn accepts(&self, owner: &str, request: u64) -> bool {
        self.open && self.owner_uid == owner && self.request_id == request
    }

    /// Apply only the current read; failures keep the current draft visible.
    pub fn accept_loaded(
        &mut self,
        owner: &str,
        request: u64,
        result: Result<EditableSelfProfile, String>,
    ) {
        if !self.accepts(owner, request) || !self.loading {
            return;
        }
        self.loading = false;
        match result {
            Ok(snapshot) if snapshot.owner_uid == self.owner_uid => {
                if !self.preserve_draft_on_load {
                    self.draft = snapshot.draft();
                } else {
                    self.notice =
                        Some("Đã tải lại hồ sơ; bản chỉnh sửa chưa lưu vẫn được giữ.".into());
                }
                self.snapshot = Some(snapshot);
                self.needs_reload = false;
                self.reload_after_ack = false;
                self.error = None;
            }
            Ok(_) => {
                self.error = Some("Hồ sơ không thuộc tài khoản đang chọn.".into());
                self.needs_reload = true;
            }
            Err(error) => {
                self.error = Some(error);
                self.needs_reload = true;
            }
        }
    }

    /// Apply only the current save. `Ok(None)` means the ACK succeeded and the read failed.
    /// Neither an error nor a refresh failure schedules another write.
    pub fn accept_saved(
        &mut self,
        owner: &str,
        request: u64,
        result: Result<Option<EditableSelfProfile>, String>,
    ) {
        if !self.accepts(owner, request) || !self.saving {
            return;
        }
        self.saving = false;
        match result {
            Ok(Some(snapshot)) if snapshot.owner_uid == self.owner_uid => {
                self.draft = snapshot.draft();
                self.snapshot = Some(snapshot);
                self.error = None;
                self.notice = Some("Đã cập nhật hồ sơ Zalo.".into());
                self.needs_reload = false;
                self.reload_after_ack = false;
            }
            Ok(None) => {
                self.error = None;
                self.notice = Some(
                    "Đã lưu hồ sơ. Chưa tải lại được dữ liệu mới; hãy tải lại trước khi lưu tiếp."
                        .into(),
                );
                self.needs_reload = true;
                self.reload_after_ack = true;
            }
            Ok(Some(_)) => {
                self.error =
                    Some("Kết quả hồ sơ không thuộc tài khoản đang chọn. Hãy tải lại.".into());
                self.needs_reload = true;
            }
            Err(error) => {
                self.error = Some(error);
                self.needs_reload = true;
            }
        }
    }

    /// Close the editor and invalidate all results still in flight.
    pub fn close(&mut self) {
        self.open = false;
        self.loading = false;
        self.saving = false;
        self.request_id = self.request_id.wrapping_add(1);
    }

    fn can_save(&self) -> bool {
        self.open
            && !self.loading
            && !self.saving
            && !self.needs_reload
            && self.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.save_block_reason().is_none() && self.draft != snapshot.draft()
            })
    }

    fn prepare_save(&mut self, today: NaiveDate) -> Option<ProfileDraft> {
        if !self.can_save() {
            return None;
        }
        match crate::profile::validate_profile_draft(&self.draft, today) {
            Ok(_) => {
                self.request_id = self.request_id.wrapping_add(1);
                self.saving = true;
                self.error = None;
                self.notice = None;
                Some(self.draft.clone())
            }
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }
}

/// Explicit user intents; the renderer performs no I/O or automatic retries.
pub(super) enum EditorAction {
    None,
    Reload,
    Save(ProfileDraft),
    SaveLocalName(String),
}

fn editor_fields(ui: &mut egui::Ui, state: &mut ProfileEditorState, pal: &ThemePalette) {
    ui.label(RichText::new("Tên hiển thị trên Zalo").color(pal.text_primary));
    ui.add(
        egui::TextEdit::singleline(&mut state.draft.name)
            .desired_width(f32::INFINITY)
            .text_color(pal.text_primary),
    );
    ui.add_space(6.0);
    ui.label(RichText::new("Ngày sinh").color(pal.text_primary));
    ui.add(
        egui::TextEdit::singleline(&mut state.draft.birthday)
            .hint_text("DD/MM/YYYY")
            .text_color(pal.text_primary)
            .desired_width(160.0),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Giới tính").color(pal.text_primary));
        ui.selectable_value(&mut state.draft.gender, Some(0), "Nam");
        ui.selectable_value(&mut state.draft.gender, Some(1), "Nữ");
        if state.draft.gender.is_none() {
            ui.label(RichText::new("Chưa chọn").color(pal.text_secondary));
        }
    });
}

fn editor_feedback(ui: &mut egui::Ui, state: &ProfileEditorState, pal: &ThemePalette) {
    if state.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Đang tải hồ sơ…");
        });
    }
    if state.saving {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Đang lưu hồ sơ…");
        });
    }
    if let Some(reason) = state
        .snapshot
        .as_ref()
        .and_then(EditableSelfProfile::save_block_reason)
    {
        ui.add(egui::Label::new(RichText::new(reason).color(pal.text_secondary)).wrap());
    }
    if let Some(notice) = &state.notice {
        ui.add(egui::Label::new(RichText::new(notice).color(pal.text_primary)).wrap());
    }
    if let Some(error) = &state.error {
        let color = if pal.is_dark {
            pal.danger
        } else {
            Color32::from_rgb(180, 30, 30)
        };
        ui.add(egui::Label::new(RichText::new(error).color(color)).wrap());
    }
    if state.needs_reload && !state.reload_after_ack {
        ui.add(
            egui::Label::new(
                RichText::new("Tải lại hồ sơ để kiểm tra trước khi lưu tiếp.")
                    .color(pal.text_secondary),
            )
            .wrap(),
        );
    }
}

fn editor_buttons(
    ui: &mut egui::Ui,
    state: &mut ProfileEditorState,
    pal: &ThemePalette,
) -> EditorAction {
    let mut action = EditorAction::None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.loading && !state.saving,
                egui::Button::new("Tải lại")
                    .fill(pal.bg_input)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border))
                    .rounding(egui::Rounding::same(8.0))
                    .min_size(egui::Vec2::new(76.0, 32.0)),
            )
            .clicked()
        {
            action = EditorAction::Reload;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_save = state.can_save();
            let save_fill = if can_save { pal.primary } else { pal.bg_input };
            let save_fg = if can_save {
                pal.accent_ink()
            } else {
                pal.text_muted
            };
            if ui
                .add_enabled(
                    can_save,
                    egui::Button::new(RichText::new("Lưu hồ sơ").color(save_fg).strong())
                        .fill(save_fill)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if can_save { pal.primary } else { pal.border },
                        ))
                        .rounding(egui::Rounding::same(8.0))
                        .min_size(egui::Vec2::new(104.0, 32.0)),
                )
                .clicked()
            {
                let today = (Utc::now() + chrono::Duration::hours(7)).date_naive();
                if let Some(draft) = state.prepare_save(today) {
                    action = EditorAction::Save(draft);
                }
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Đóng").color(pal.text_secondary))
                        .fill(pal.bg_input)
                        .stroke(egui::Stroke::new(1.0_f32, pal.border))
                        .rounding(egui::Rounding::same(8.0))
                        .min_size(egui::Vec2::new(72.0, 32.0)),
                )
                .clicked()
            {
                state.close();
            }
        });
    });
    action
}

fn local_name_editor(
    ui: &mut egui::Ui,
    state: &mut ProfileEditorState,
    pal: &ThemePalette,
) -> EditorAction {
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new("Tên hiển thị riêng trong Zalite").strong());
    ui.label(
        RichText::new("Có thể dùng emoji và ký tự đặc biệt. Để trống để dùng tên Zalo.")
            .size(12.0)
            .color(pal.text_secondary),
    );
    ui.add_space(4.0);
    let mut action = EditorAction::None;
    ui.horizontal(|ui| {
        let input_w = (ui.available_width() - 114.0).max(160.0);
        ui.add(
            egui::TextEdit::singleline(&mut state.local_name)
                .hint_text("Tên riêng trên máy này")
                .char_limit(80)
                .desired_width(input_w),
        );
        if ui
            .add(
                egui::Button::new(RichText::new("Lưu tên riêng").color(pal.text_primary))
                    .fill(pal.bg_input)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border))
                    .rounding(egui::Rounding::same(7.0))
                    .min_size(egui::Vec2::new(104.0, 28.0)),
            )
            .clicked()
        {
            action = EditorAction::SaveLocalName(state.local_name.trim().to_owned());
        }
    });
    if let Some(error) = &state.local_name_error {
        ui.colored_label(pal.danger, error);
    }
    action
}

/// Render a centered, editable self-profile modal and return only explicit actions.
pub(super) fn render(
    ctx: &egui::Context,
    state: &mut ProfileEditorState,
    pal: &ThemePalette,
) -> EditorAction {
    if !state.open {
        return EditorAction::None;
    }
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        state.close();
        return EditorAction::None;
    }
    let mut open = state.open;
    let mut action = EditorAction::None;

    egui::Area::new(egui::Id::new("self_profile_editor_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(ctx.screen_rect().min)
        .show(ctx, |ui| {
            let rect = ctx.screen_rect();
            ui.allocate_rect(rect, egui::Sense::click());
            ui.painter()
                .rect_filled(rect, egui::Rounding::ZERO, Color32::from_black_alpha(130));
        });

    egui::Window::new("Chỉnh sửa hồ sơ Zalo")
        .id(egui::Id::new("self_profile_editor"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .default_width(430.0)
        .min_width(430.0)
        .max_width(430.0)
        .max_height((ctx.screen_rect().height() * 0.85).max(320.0))
        .open(&mut open)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .scroll([false, true])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(pal.bg_elevated)
                .stroke(egui::Stroke::new(1.0_f32, pal.border))
                .rounding(egui::Rounding::same(12.0))
                .inner_margin(egui::Margin::same(18.0)),
        )
        .show(ctx, |ui| {
            ui.visuals_mut().override_text_color = Some(pal.text_primary);
            ui.add(
                egui::Label::new(
                    RichText::new("Thay đổi được cập nhật lên hồ sơ Zalo khi bấm Lưu.")
                        .size(12.2)
                        .color(pal.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            ui.add_enabled_ui(
                state.snapshot.is_some() && !state.loading && !state.saving,
                |ui| {
                    editor_fields(ui, state, pal);
                },
            );
            ui.add_space(8.0);
            editor_feedback(ui, state, pal);
            ui.add_space(6.0);
            let local = local_name_editor(ui, state, pal);
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            let footer = editor_buttons(ui, state, pal);
            action = if !matches!(footer, EditorAction::None) {
                footer
            } else {
                local
            };
        });
    if !open && state.open {
        state.close();
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot(owner: &str, name: &str) -> EditableSelfProfile {
        crate::profile::parse_editable_self(
            owner,
            &json!({"error_code":0,"data":{"profile":{
                "userId":owner,"displayName":name,"sdob":"15/08/2004","gender":1
            }}}),
            Some(&json!({"error_code":0,"data":{"pkgId":0,"biz":null}})),
        )
        .unwrap()
    }
    fn loaded() -> ProfileEditorState {
        let mut state = ProfileEditorState::default();
        state.begin_load("self-a".into());
        state.accept_loaded(
            "self-a",
            state.request_id,
            Ok(snapshot("self-a", "Tên ban đầu")),
        );
        state
    }
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 13).unwrap()
    }

    #[test]
    fn stale_or_duplicate_load_results_do_not_overwrite_current_edits() {
        let mut state = ProfileEditorState::default();
        state.begin_load("self-a".into());
        let request = state.request_id;
        state.accept_loaded("other", request, Ok(snapshot("other", "Sai tài khoản")));
        state.accept_loaded("self-a", request.wrapping_sub(1), Err("Kết quả cũ".into()));
        assert!(state.loading && state.snapshot.is_none());
        state.accept_loaded("self-a", request, Ok(snapshot("self-a", "Tên ban đầu")));
        state.draft.name = "Chưa lưu".into();
        state.accept_loaded("self-a", request, Ok(snapshot("self-a", "Bản lặp")));
        assert_eq!(state.draft.name, "Chưa lưu");
    }

    #[test]
    fn manual_reload_keeps_dirty_draft_but_refreshes_snapshot() {
        let mut state = loaded();
        state.draft.name = "Tên chưa lưu".into();
        state.begin_load("self-a".into());
        state.accept_loaded(
            "self-a",
            state.request_id,
            Ok(snapshot("self-a", "Tên mới từ máy chủ")),
        );
        assert_eq!(state.draft.name, "Tên chưa lưu");
        assert_eq!(state.snapshot.as_ref().unwrap().name, "Tên mới từ máy chủ");
        assert!(state.notice.as_deref().unwrap().contains("vẫn được giữ"));
    }

    #[test]
    fn failed_save_keeps_draft_and_requires_explicit_reload() {
        let mut state = loaded();
        state.draft.name = "Bản chỉnh sửa".into();
        assert!(state.prepare_save(today()).is_some());
        let request = state.request_id;
        state.accept_saved("self-a", request.wrapping_sub(1), Err("Cũ".into()));
        assert!(state.saving);
        state.accept_saved("self-a", request, Err("Không lưu được".into()));
        assert!(!state.saving && state.error.is_some());
        assert_eq!(state.draft.name, "Bản chỉnh sửa");
        assert!(state.prepare_save(today()).is_none());
        assert_eq!(state.request_id, request);
    }

    #[test]
    fn successful_ack_with_failed_refresh_never_produces_another_save() {
        let mut state = loaded();
        state.draft.name = "Tên yêu cầu".into();
        state.prepare_save(today()).unwrap();
        let request = state.request_id;
        state.accept_saved("self-a", request, Ok(None));
        assert!(state.error.is_none() && state.notice.as_deref().unwrap().contains("Đã lưu"));
        assert_eq!(state.draft.name, "Tên yêu cầu");
        assert!(state.prepare_save(today()).is_none());
        assert_eq!(state.request_id, request);
        state.begin_load("self-a".into());
        state.accept_loaded(
            "self-a",
            state.request_id,
            Ok(snapshot("self-a", "Tên đã được máy chủ chuẩn hóa")),
        );
        assert_eq!(state.draft.name, "Tên đã được máy chủ chuẩn hóa");
        assert!(!state.can_save());
    }

    #[test]
    fn closing_and_switching_owner_rejects_inflight_results() {
        let mut state = loaded();
        state.draft.name = "Bản nháp tài khoản A".into();
        let old = state.request_id;
        state.close();
        state.accept_loaded("self-a", old, Ok(snapshot("self-a", "Kết quả muộn")));
        assert!(!state.open);
        state.begin_load("self-b".into());
        assert!(state.draft.name.is_empty());
        state.accept_loaded("self-a", old, Ok(snapshot("self-a", "Sai tài khoản")));
        assert!(state.loading && state.snapshot.is_none());
        state.accept_loaded(
            "self-b",
            state.request_id,
            Ok(snapshot("self-b", "Tài khoản B")),
        );
        assert_eq!(state.draft.name, "Tài khoản B");
    }
}
