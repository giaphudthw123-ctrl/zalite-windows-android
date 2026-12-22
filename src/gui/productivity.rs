//! Account-local productivity UI; all disk work is ordered through the worker.
use super::*;
use crate::productivity::{Action, Draft, Snapshot, Update};
#[derive(Default)]
pub(super) struct State {
    account: String,
    requested: bool,
    loaded: bool,
    bound: String,
    pending_jump: Option<(String, String)>,
    drafts: HashMap<String, Draft>,
    failed: HashMap<String, std::collections::VecDeque<Draft>>,
    pub snapshot: Snapshot,
    pub open: bool,
    pub tab: usize,
    query: String,
    generation: u64,
    search_pending: Option<std::time::Instant>,
    results: Vec<crate::store::StoredMessage>,
    last_tick: Option<std::time::Instant>,
    reminder_target: Option<(String, ChatMessage)>,
    pub quitting: bool,
    pub status: String,
    pending: HashMap<String, Draft>,
    note_edits: HashMap<String, String>,
    fired: Vec<crate::productivity::Reminder>,
    catalog_loaded: bool,
    catalog_query: String,
    catalog_items: Vec<crate::business_catalog::Product>,
    catalog_form: crate::business_catalog::Product,
    catalog_delete_id: Option<String>,
    catalog_mutation_pending: bool,
    catalog_image_request_id: u64,
    catalog_image_loading: bool,
    catalog_preview: Option<(String, TextureHandle)>,
}
impl ZaloGuiApp {
    /// Enqueue exactly the draft currently bound to the visible conversation.
    pub(super) fn enqueue_composer(
        &mut self,
        tx: Option<&tokio::sync::mpsc::UnboundedSender<WorkerCmd>>,
        thread: &str,
        is_group: bool,
    ) {
        if !self.composer_bound_to(thread) || self.input_message.trim().is_empty() {
            return;
        }
        let command = WorkerCmd::SendMessage {
            owner_uid: self.user_uin.clone(),
            epoch: self.thread_persist_epoch,
            to_id: thread.to_owned(),
            text: emoji_input::expand_for_send(self.input_message.trim()).into_owned(),
            is_group,
            draft: Box::new(self.current_draft()),
        };
        if !tx.is_some_and(|sender| sender.send(command).is_ok()) {
            self.show_toast("Chưa gửi được, nội dung vẫn ở ô soạn.");
            return;
        }
        self.input_message.clear();
        self.dismissed_sticker_suggest_for.clear();
        self.composer_sticker_selected = None;
        self.replying_to = None;
        self.reply_auto_mention = None;
        self.composer_mentions.clear();
    }

    /// Keep the caption and preview until this specific file has entered the queue.
    pub(super) fn enqueue_composer_file(
        &mut self,
        tx: Option<&tokio::sync::mpsc::UnboundedSender<WorkerCmd>>,
        thread: &str,
        is_group: bool,
        images_only: bool,
        path: Option<std::path::PathBuf>,
    ) -> bool {
        if !self.composer_bound_to(thread) {
            return false;
        }
        let caption = if path.is_some() {
            emoji_input::expand_for_send(self.input_message.trim()).into_owned()
        } else {
            self.input_message.trim().to_owned()
        };
        let command = WorkerCmd::PickAndSendAttachment {
            owner_uid: self.user_uin.clone(),
            epoch: self.thread_persist_epoch,
            to_id: thread.to_owned(),
            is_group,
            images_only,
            caption,
            preset_path: path,
            original_hd: self.send_hd_original,
        };
        if !tx.is_some_and(|sender| sender.send(command).is_ok()) {
            self.show_toast("Không thể gửi tệp, vui lòng thử lại.");
            return false;
        }
        self.input_message.clear();
        self.dismissed_sticker_suggest_for.clear();
        self.composer_sticker_selected = None;
        true
    }

    /// Send the pasted image first. A partial queue failure leaves unsent files for retry.
    pub(super) fn enqueue_pending_files(
        &mut self,
        tx: Option<&tokio::sync::mpsc::UnboundedSender<WorkerCmd>>,
        thread: &str,
        is_group: bool,
    ) {
        if let Some((path, ..)) = &self.pending_clipboard_image {
            if !self.enqueue_composer_file(tx, thread, is_group, true, Some(path.clone())) {
                return;
            }
            self.pending_clipboard_image = None;
        }
        let mut queued = 0;
        while let Some(file) = self.pending_drop_files.get(queued) {
            if !self.enqueue_composer_file(tx, thread, is_group, false, Some(file.path.clone())) {
                break;
            }
            queued += 1;
        }
        self.pending_drop_files.drain(..queued);
    }

    fn composer_bound_to(&self, thread: &str) -> bool {
        self.is_logged_in
            && self.user_uin == self.productivity.account
            && self.productivity.bound == thread
            && self.threads.get(self.selected_thread_index).is_some_and(|t| t.id == thread)
    }

    fn composer_vacant(&self) -> bool {
        self.input_message.is_empty()
            && self.replying_to.is_none()
            && self.pending_clipboard_image.is_none()
            && self.pending_drop_files.is_empty()
            && !self.ime_active
    }

    /// Preserve a newer draft, including an empty reply with a selected quote.
    pub(super) fn recover_failed_send(&mut self, draft: Draft) {
        let thread = draft.thread_id.clone();
        if thread.is_empty() || draft.text.is_empty() {
            return;
        }
        let bound = self.productivity.bound == thread;
        let vacant = if bound {
            self.composer_bound_to(&thread) && self.composer_vacant()
        } else {
            self.productivity.drafts.get(&thread).is_none_or(|d| {
                d.text.is_empty() && d.reply.is_none()
            })
        };
        if vacant && self.productivity.loaded {
            self.store_current_draft(draft);
            if bound {
                self.restore_draft(thread);
            }
        } else {
            // Until the initial snapshot arrives there may still be a persisted draft.
            self.productivity.failed.entry(thread).or_default().push_back(draft);
        }
    }

    /// A login reset invalidates previous attempts even if the UID stays the same.
    pub(super) fn clear_failed_sends(&mut self) {
        self.productivity.failed.clear();
    }

    fn can_restore_send(&self, thread: &str) -> bool {
        self.productivity.loaded && self.composer_bound_to(thread) && self.composer_vacant()
    }

    fn recover_next_send(&mut self, thread: &str) {
        if !self.can_restore_send(thread) {
            return;
        }
        if let Some(draft) = self.productivity.failed.get_mut(thread).and_then(|q| q.pop_front()) {
            self.store_current_draft(draft);
            self.restore_draft(thread.to_owned());
        }
    }

    /// Keep older failures actionable without automatically sending them again.
    pub(super) fn render_failed_sends(&mut self, ui: &mut egui::Ui, thread: &str) {
        let Some(queue) = self.productivity.failed.get(thread).filter(|q| !q.is_empty()) else {
            return;
        };
        let count = queue.len();
        let can_restore = self.can_restore_send(thread);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{count} tin chưa gửi"));
            if ui.add_enabled(can_restore, egui::Button::new("Khôi phục tin đầu")).clicked() {
                self.recover_next_send(thread);
            }
            if !self.productivity.loaded {
                ui.label("Đang tải bản nháp…");
            } else if !can_restore {
                ui.label("Để trống ô soạn trước khi khôi phục.");
            }
        });
    }

    pub(super) fn local_action(&self, action: Action) -> bool {
        WORKER_TX.get().is_some_and(|tx| {
            tx.send(WorkerCmd::Productivity {
                account: self.user_uin.clone(),
                action,
            })
            .is_ok()
        })
    }
    pub(super) fn flush_local_draft(&self) {
        if !self.user_uin.is_empty() {
            self.local_action(Action::Draft(self.current_draft()));
        }
    }
    pub(super) fn local_draft_preview(&self, thread: &str) -> Option<String> {
        self.productivity
            .drafts
            .get(thread)
            .filter(|d| !d.text.is_empty() || d.reply.is_some())
            .map(|d| format!("Nháp: {}", d.text.chars().take(80).collect::<String>()))
    }
    fn current_draft(&self) -> Draft {
        Draft {
            thread_id: self.productivity.bound.clone(),
            text: self.input_message.clone(),
            reply: self.replying_to.clone(),
            auto_mention: self
                .reply_auto_mention
                .as_ref()
                .map(|p| (p.uid.clone(), p.name.clone())),
            mentions: self
                .composer_mentions
                .iter()
                .map(|p| (p.uid.clone(), p.name.clone()))
                .collect(),
        }
    }
    fn store_current_draft(&mut self, draft: Draft) {
        if draft.thread_id.is_empty() {
            return;
        }
        let changed = self
            .productivity
            .drafts
            .get(&draft.thread_id)
            .map(|d| serde_json::to_string(d).ok())
            != Some(serde_json::to_string(&draft).ok());
        self.productivity
            .drafts
            .insert(draft.thread_id.clone(), draft.clone());
        if changed {
            if self.productivity.loaded {
                self.local_action(Action::Draft(draft));
            } else {
                self.productivity
                    .pending
                    .insert(draft.thread_id.clone(), draft);
            }
        }
    }
    fn restore_draft(&mut self, thread: String) {
        self.productivity.bound = thread.clone();
        let draft = self
            .productivity
            .drafts
            .get(&thread)
            .cloned()
            .unwrap_or_default();
        self.input_message = draft.text;
        self.replying_to = draft.reply;
        self.composer_mentions = draft
            .mentions
            .into_iter()
            .map(|(uid, name)| crate::chat::MentionPick { uid, name })
            .collect();
        self.reply_auto_mention = draft
            .auto_mention
            .map(|(uid, name)| crate::chat::MentionPick { uid, name });
    }
    pub(super) fn local_begin(&mut self, ctx: &egui::Context) -> Draft {
        if self.productivity.account != self.user_uin {
            self.productivity = State {
                account: self.user_uin.clone(),
                ..Default::default()
            };
            self.input_message.clear();
            self.cancel_reply();
            self.composer_mentions.clear();
        }
        if !self.productivity.requested {
            self.productivity.requested = self.local_action(Action::Load);
        }
        if self
            .productivity
            .last_tick
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.local_action(Action::Tick);
            self.productivity.last_tick = Some(std::time::Instant::now());
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        let selected = self
            .threads
            .get(self.selected_thread_index)
            .map(|t| t.id.clone())
            .unwrap_or_default();
        if self.productivity.bound != selected {
            self.store_current_draft(self.current_draft());
            self.restore_draft(selected);
        }
        self.current_draft()
    }
    pub(super) fn local_end(&mut self, before: Draft) {
        let selected = self
            .threads
            .get(self.selected_thread_index)
            .map(|t| t.id.clone())
            .unwrap_or_default();
        if selected != self.productivity.bound {
            self.productivity.pending_jump = None;
            self.store_current_draft(before);
            self.restore_draft(selected);
        } else if self.productivity.loaded
            || !self.input_message.is_empty()
            || self
                .productivity
                .drafts
                .contains_key(&self.productivity.bound)
        {
            self.store_current_draft(self.current_draft());
        }
    }
    pub(super) fn local_update(&mut self, account: String, update: Result<Update, String>) {
        if account != self.user_uin {
            return;
        }
        match update {
            Ok(Update::Located { thread, reference }) => {
                if self.productivity.pending_jump.as_ref()
                    != Some(&(thread.id.clone(), reference.clone()))
                {
                    return;
                }
                self.productivity.pending_jump = None;
                self.store_current_draft(self.current_draft());
                let thread_id = thread.id.clone();
                if let Some(existing) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    crate::chat::merge_thread_into(existing, thread, true);
                } else {
                    self.threads.push(thread);
                }
                if let Some(index) = self.threads.iter().position(|t| t.id == thread_id) {
                    self.selected_thread_index = index;
                    self.restore_draft(thread_id.clone());
                }
                self.filter_starred_only = false;
                self.in_chat_search_open = false;
                self.in_chat_search_query.clear();
                self.quote_jump = Some(QuoteJump {
                    thread_id,
                    reference,
                    highlight_until: std::time::Instant::now() + Duration::from_secs(5),
                    scroll_pending: true,
                });
            }
            Ok(Update::Snapshot(snapshot)) => {
                let first = !self.productivity.loaded;
                for draft in &snapshot.drafts {
                    self.productivity
                        .drafts
                        .entry(draft.thread_id.clone())
                        .or_insert_with(|| draft.clone());
                }
                self.productivity.snapshot = snapshot;
                self.productivity.loaded = true;
                if first {
                    for draft in std::mem::take(&mut self.productivity.pending).into_values() {
                        self.local_action(Action::Draft(draft));
                    }
                }
                if first && self.input_message.is_empty() {
                    self.restore_draft(self.productivity.bound.clone());
                }
            }
            Ok(Update::Found {
                generation,
                messages,
            }) if generation == self.productivity.generation => {
                self.productivity.results = messages
            }
            Ok(Update::Due(items)) if !items.is_empty() => {
                for item in &items {
                    self.show_toast(format!("Nhắc hẹn: {}", item.preview));
                    if self.settings.enable_notifications {
                        if let Some(tx) = WORKER_TX.get() {
                            let _ = tx.send(WorkerCmd::PostNativeNotification {
                                title: "Nhắc hẹn tin nhắn".into(),
                                body: item.preview.clone(),
                                avatar_url: None,
                            });
                        }
                    }
                }
                self.productivity.fired.extend(items);
                self.productivity.open = true;
                self.productivity.tab = 1;
                self.local_action(Action::Load);
            }
            Ok(Update::Catalog { products, modified }) => {
                self.productivity.catalog_items = products;
                self.productivity.catalog_loaded = true;
                if modified && self.productivity.catalog_mutation_pending {
                    self.productivity.catalog_form = Default::default();
                    self.productivity.catalog_preview = None;
                    self.productivity.catalog_image_request_id =
                        self.productivity.catalog_image_request_id.wrapping_add(1);
                    self.productivity.catalog_image_loading = false;
                    self.productivity.catalog_query.clear();
                    self.productivity.catalog_delete_id = None;
                    self.productivity.catalog_mutation_pending = false;
                    self.productivity.status = "Đã lưu danh mục trên máy.".into();
                }
            }
            Ok(Update::QuitReady) => std::process::exit(0),
            Err(error) => {
                self.productivity.quitting = false;
                self.productivity.catalog_mutation_pending = false;
                self.productivity.status = error.clone();
                self.show_toast(error);
            }
            _ => {}
        }
    }
    pub(super) fn request_local_quit(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if !self.productivity.quitting {
            self.productivity.quitting = true;
            if !self.local_action(Action::Quit(self.current_draft())) {
                self.productivity.quitting = false;
                self.show_toast("Không thể lưu bản nháp: tác vụ nền chưa sẵn sàng.");
            }
        }
    }
    pub(super) fn open_local_reminder(&mut self, thread: String, message: ChatMessage) {
        self.productivity.reminder_target = Some((thread, message));
        self.productivity.tab = 1;
        self.productivity.open = true;
    }
    fn jump_local(&mut self, thread: &str, msg: &str) {
        self.productivity.pending_jump = Some((thread.to_owned(), msg.to_owned()));
        self.local_action(Action::Locate {
            thread: thread.to_owned(),
            msg: msg.to_owned(),
        });
        self.productivity.open = false;
    }
    pub(super) fn local_image_picked(
        &mut self,
        ctx: &egui::Context,
        account: String,
        request_id: u64,
        result: Result<Option<(String, egui::ColorImage)>, String>,
    ) {
        if account != self.user_uin || request_id != self.productivity.catalog_image_request_id {
            return;
        }
        self.productivity.catalog_image_loading = false;
        match result {
            Ok(Some((path, image))) => {
                let texture = ctx.load_texture(
                    format!("catalog-{request_id}"),
                    image,
                    TextureOptions::LINEAR,
                );
                self.productivity.catalog_form.image_path = path.clone();
                self.productivity.catalog_preview = Some((path, texture));
            }
            Ok(None) => {}
            Err(error) => {
                self.productivity.status = error.clone();
                self.show_toast(error);
            }
        }
    }
    pub(super) fn local_image_preview(
        &mut self,
        ctx: &egui::Context,
        account: String,
        path: String,
        result: Result<egui::ColorImage, String>,
    ) {
        if account != self.user_uin || self.productivity.catalog_form.image_path != path {
            return;
        }
        match result {
            Ok(image) => {
                let texture = ctx.load_texture(
                    format!("catalog-preview-{path}"),
                    image,
                    TextureOptions::LINEAR,
                );
                self.productivity.catalog_preview = Some((path, texture));
            }
            Err(error) => self.productivity.status = error,
        }
    }
    fn request_catalog_preview(&self, path: &str) {
        if let Some(tx) = WORKER_TX.get() {
            let _ = tx.send(WorkerCmd::PreviewCatalogImage {
                account: self.user_uin.clone(),
                path: path.to_owned(),
            });
        }
    }
    fn render_catalog_tab(&mut self, ui: &mut egui::Ui) {
        use crate::business_catalog::{composer_card, Product};
        ui.label("Danh mục riêng trên máy. Đây không phải Catalog zBusiness hiển thị trong Zalo.");
        if !self.productivity.catalog_loaded {
            self.productivity.catalog_loaded =
                self.local_action(Action::CatalogList(String::new()));
        }
        ui.horizontal(|ui| {
            ui.label("Tìm sản phẩm:");
            ui.text_edit_singleline(&mut self.productivity.catalog_query);
            if ui.button("Tìm").clicked() {
                self.local_action(Action::CatalogList(self.productivity.catalog_query.clone()));
            }
            if ui.button("Hiện mới nhất").clicked() {
                self.productivity.catalog_query.clear();
                self.local_action(Action::CatalogList(String::new()));
            }
        });
        ui.label("Hiển thị tối đa 200 kết quả; nhập mã hoặc tên để tìm thêm.");
        ui.separator();
        ui.group(|ui| {
            ui.label(if self.productivity.catalog_form.id.is_empty() {
                "Thêm sản phẩm"
            } else {
                "Sửa sản phẩm"
            });
            ui.horizontal(|ui| {
                ui.label("Tên");
                ui.text_edit_singleline(&mut self.productivity.catalog_form.name);
                ui.label("Mã SKU");
                ui.text_edit_singleline(&mut self.productivity.catalog_form.sku);
            });
            ui.horizontal(|ui| {
                ui.label("Giá (đ)");
                ui.add(
                    egui::DragValue::new(&mut self.productivity.catalog_form.price_vnd)
                        .range(0..=i64::MAX)
                        .speed(1_000.0),
                );
                ui.label("Biến thể");
                ui.text_edit_singleline(&mut self.productivity.catalog_form.variants);
            });
            ui.label("Mô tả gửi kèm thẻ sản phẩm");
            ui.text_edit_multiline(&mut self.productivity.catalog_form.description);
            ui.label("Ghi chú tồn kho (chỉ lưu trên máy)");
            ui.text_edit_singleline(&mut self.productivity.catalog_form.stock_note);
            ui.horizontal(|ui| {
                if ui.button("Chọn ảnh PNG/JPEG/GIF...").clicked()
                    && !self.productivity.catalog_image_loading
                {
                    self.productivity.catalog_image_request_id =
                        self.productivity.catalog_image_request_id.wrapping_add(1);
                    let request_id = self.productivity.catalog_image_request_id;
                    self.productivity.catalog_image_loading = WORKER_TX.get().is_some_and(|tx| {
                        tx.send(WorkerCmd::PickCatalogImage {
                            account: self.user_uin.clone(),
                            request_id,
                        })
                        .is_ok()
                    });
                    if !self.productivity.catalog_image_loading {
                        self.productivity.status = "Không mở được bộ chọn ảnh".into();
                    }
                }
                if self.productivity.catalog_image_loading {
                    ui.spinner();
                }
                if !self.productivity.catalog_form.image_path.is_empty()
                    && ui.button("Bỏ ảnh").clicked()
                {
                    self.productivity.catalog_form.image_path.clear();
                    self.productivity.catalog_preview = None;
                    self.productivity.catalog_image_request_id =
                        self.productivity.catalog_image_request_id.wrapping_add(1);
                    self.productivity.catalog_image_loading = false;
                }
            });
            if let Some((path, texture)) = &self.productivity.catalog_preview {
                if path == &self.productivity.catalog_form.image_path {
                    ui.image((texture.id(), texture.size_vec2()));
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Lưu sản phẩm").clicked()
                    && !self.productivity.catalog_mutation_pending
                {
                    let product = self.productivity.catalog_form.clone();
                    self.productivity.catalog_mutation_pending =
                        self.local_action(Action::CatalogSave(product));
                }
                if ui.button("Tạo sản phẩm khác").clicked() {
                    self.productivity.catalog_form = Product::default();
                    self.productivity.catalog_preview = None;
                    self.productivity.catalog_image_request_id =
                        self.productivity.catalog_image_request_id.wrapping_add(1);
                    self.productivity.catalog_image_loading = false;
                }
            });
        });
        ui.separator();
        for product in self.productivity.catalog_items.clone() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(&product.name);
                    if !product.sku.is_empty() {
                        ui.label(format!("· {}", product.sku));
                    }
                    ui.label(format!("· {} đ", product.price_vnd));
                });
                ui.horizontal(|ui| {
                    if ui.button("Sửa").clicked() {
                        self.productivity.catalog_form = product.clone();
                        self.productivity.catalog_preview = None;
                        self.productivity.catalog_image_request_id =
                            self.productivity.catalog_image_request_id.wrapping_add(1);
                        self.productivity.catalog_image_loading = false;
                        if !product.image_path.is_empty() {
                            self.request_catalog_preview(&product.image_path);
                        }
                    }
                    if ui.button("Chèn vào ô soạn").clicked() {
                        if self.threads.get(self.selected_thread_index).is_some() {
                            if !self.input_message.is_empty() {
                                self.input_message.push_str("\n\n");
                            }
                            self.input_message.push_str(&composer_card(&product));
                            if !product.image_path.is_empty() {
                                match crate::business_catalog::managed_image_path(
                                    std::path::Path::new("."),
                                    &product.image_path,
                                ) {
                                    Ok(path) => {
                                        if !self.queue_pending_composer_file(ui.ctx(), path) {
                                            self.show_toast(
                                                "Không thêm được ảnh sản phẩm vào ô soạn.",
                                            );
                                        }
                                    }
                                    _ => {
                                        self.show_toast("Không thêm được ảnh sản phẩm vào ô soạn.")
                                    }
                                }
                            }
                            self.productivity.open = false;
                            self.show_toast(
                                "Đã chèn thẻ sản phẩm. Kiểm tra người nhận trước khi gửi.",
                            );
                        } else {
                            self.show_toast("Hãy chọn hội thoại trước khi chèn sản phẩm.");
                        }
                    }
                    if ui.button("Xóa...").clicked() {
                        self.productivity.catalog_delete_id = Some(product.id.clone());
                    }
                });
                if self.productivity.catalog_delete_id.as_deref() == Some(product.id.as_str()) {
                    ui.horizontal(|ui| {
                        ui.label("Xóa sản phẩm này khỏi máy?");
                        if ui.button("Xác nhận xóa").clicked()
                            && !self.productivity.catalog_mutation_pending
                        {
                            self.productivity.catalog_mutation_pending =
                                self.local_action(Action::CatalogDelete(product.id.clone()));
                        }
                        if ui.button("Hủy").clicked() {
                            self.productivity.catalog_delete_id = None;
                        }
                    });
                }
            });
        }
    }
    pub(super) fn render_local_window(&mut self, ctx: &egui::Context) {
        if !self.productivity.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Tin nhắn của bạn").open(&mut open).default_width(600.0).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| { for (tab,label) in [(0,"Đã lưu"),(1,"Nhắc hẹn"),(2,"Tìm nâng cao"),(3,"Sản phẩm của tôi")] { ui.selectable_value(&mut self.productivity.tab,tab,label); } });
            ui.label(&self.productivity.status);
            egui::ScrollArea::vertical().max_height(500.0).show(ui,|ui| match self.productivity.tab {
                0 => {
                    let items=self.productivity.snapshot.saved.clone();
                    if items.is_empty() { ui.label("Chọn Đánh dấu sao trên tin nhắn để lưu tại đây."); }
                    for item in items { ui.group(|ui| {
                        ui.label(format!("{} · {}",item.message.sender_name, item.message.thread_id));
                        ui.label(&item.message.text);
                        let mut note=self.productivity.note_edits.entry(item.message.msg_id.clone()).or_insert_with(||item.note.clone()).clone();
                        let response=ui.text_edit_multiline(&mut note);
                        if response.changed() { self.productivity.note_edits.insert(item.message.msg_id.clone(),note.clone()); }
                        if response.lost_focus() && note!=item.note { self.local_action(Action::Save { thread:item.message.thread_id.clone(),msg:item.message.msg_id.clone(),note:Some(note) }); }
                        ui.horizontal(|ui| {
                            if ui.button("Đến hội thoại").clicked() { self.jump_local(&item.message.thread_id,&item.message.msg_id); }
                            if ui.button("Bỏ lưu").clicked() {
                                for thread in &mut self.threads { for message in &mut thread.messages { if message.id==item.message.msg_id { message.is_starred=false; } } }
                                self.persist_threads_async();
                                self.local_action(Action::Save { thread:item.message.thread_id,msg:item.message.msg_id,note:None }); }
                        });
                    }); }
                }
                1 => {
                    if let Some((thread,msg))=self.productivity.reminder_target.clone() {
                        ui.label(format!("Nhắc riêng bạn: {}",msg.text));
                        ui.horizontal_wrapped(|ui| { for (seconds,label) in [(900,"Sau 15 phút"),(3600,"Sau 1 giờ"),(86400,"Ngày mai")] {
                            if ui.button(label).clicked() { self.local_action(Action::Remind { thread:thread.clone(),msg:msg.id.clone(),due:crate::login::unix_now() as i64+seconds,preview:msg.text.clone() }); self.productivity.reminder_target=None; }
                        } });
                    }
                    let mut items=self.productivity.snapshot.reminders.clone();
                    items.extend(self.productivity.fired.clone());
                    if items.is_empty() { ui.label("Chưa có nhắc hẹn. Chọn Nhắc hẹn trong menu tin nhắn."); }
                    for item in items { ui.group(|ui| {
                        ui.label(&item.preview); ui.label(crate::clock::message_time(item.due_at*1000));
                        ui.horizontal(|ui| { if ui.button("Đến hội thoại").clicked() { self.jump_local(&item.thread_id,&item.msg_id); } if ui.button("Hủy nhắc").clicked() { self.productivity.fired.retain(|r|r.id!=item.id); self.local_action(Action::RemoveReminder(item.id)); } });
                    }); }
                }
                3 => self.render_catalog_tab(ui),
                _ => {
                    ui.label("from:tên hoặc ID · in:hội thoại · has:image/file/voice/link · before:YYYY-MM-DD · after:YYYY-MM-DD · is:saved · is:pinned · #tag · \"cụm từ\"");
                    ui.label("Tối đa 200 kết quả mới nhất; thêm bộ lọc để thu hẹp.");
                    let changed=ui.text_edit_singleline(&mut self.productivity.query).changed();
                    if changed {self.productivity.generation+=1;self.productivity.search_pending=Some(std::time::Instant::now());}
                    if ui.button("Tìm trong lịch sử đã lưu").clicked() || self.productivity.search_pending.is_some_and(|t|t.elapsed()>=Duration::from_millis(250)) {
                        self.productivity.search_pending=None;
                        self.local_action(Action::Search{generation:self.productivity.generation,query:self.productivity.query.clone()});
                    }
                    if self.productivity.search_pending.is_some(){ctx.request_repaint_after(Duration::from_millis(250));}
                    for message in self.productivity.results.clone() { if ui.button(format!("{} · {}",message.sender_name,message.text)).clicked() { self.jump_local(&message.thread_id,&message.msg_id); } }
                }
            });
        });
        self.productivity.open &= open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(ctx: &egui::Context) -> ZaloGuiApp {
        let mut app = ZaloGuiApp::test_stub(ctx);
        app.is_logged_in = true;
        app.user_uin = "owner".into();
        app.productivity.account = app.user_uin.clone();
        app.productivity.loaded = true;
        app.threads = ["A", "B", "C"].map(|id| Thread {
            id: id.into(),
            is_group: true,
            ..Default::default()
        }).into();
        app.restore_draft("A".into());
        app
    }

    fn fail(app: &mut ZaloGuiApp, ctx: &egui::Context, epoch: u64, text: &str) {
        let event = GuiEvent::SendFailed {
            owner_uid: "owner".into(),
            epoch,
            draft: Box::new(Draft {
                thread_id: "A".into(),
                text: text.into(),
                reply: Some(ChatMessage { id: "quote".into(), ..Default::default() }),
                auto_mention: Some(("member".into(), "Lan".into())),
                mentions: vec![("member".into(), "Lan".into())],
            }),
            error: "Mất kết nối".into(),
        };
        assert!(app.event_tx.send(event).is_ok());
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.check_events(ctx));
    }

    #[test]
    fn failed_send_in_a_never_populates_b_or_c() {
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        app.selected_thread_index = 1;
        app.local_begin(&ctx);
        fail(&mut app, &ctx, 0, "@Lan Đợi nhé 👋");
        assert!(app.input_message.is_empty());
        assert!(app.replying_to.is_none());
        app.input_message = "nháp B".into();
        fail(&mut app, &ctx, 0, "tin thứ hai");
        assert_eq!(app.input_message, "nháp B");
        app.selected_thread_index = 2;
        app.local_begin(&ctx);
        assert!(app.input_message.is_empty());
        app.selected_thread_index = 0;
        app.local_begin(&ctx);
        assert_eq!(app.input_message, "@Lan Đợi nhé 👋");
        assert_eq!(app.replying_to.as_ref().unwrap().id, "quote");
        assert_eq!(app.reply_auto_mention.as_ref(), app.composer_mentions.first());
        assert_eq!(app.productivity.failed["A"][0].text, "tin thứ hai");
    }

    #[test]
    fn late_send_failure_preserves_new_draft_and_rejects_previous_login() {
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        app.input_message = "nháp mới".into();
        fail(&mut app, &ctx, 0, "một");
        fail(&mut app, &ctx, 0, "hai");
        assert_eq!(app.input_message, "nháp mới");
        assert_eq!(app.productivity.failed["A"].len(), 2);
        app.input_message.clear();
        app.recover_next_send("A");
        assert_eq!(app.input_message, "một");
        app.reset_account_editors();
        app.input_message.clear();
        app.cancel_reply();
        fail(&mut app, &ctx, 0, "phiên cũ");
        assert!(app.input_message.is_empty());
        assert!(app.productivity.failed.is_empty());
    }

    #[test]
    fn pending_snapshot_prevents_manual_recovery_over_saved_draft() {
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        app.productivity.loaded = false;
        fail(&mut app, &ctx, 0, "cần khôi phục");
        app.recover_next_send("A");
        assert!(app.input_message.is_empty());
        assert!(app.productivity.pending.is_empty());
        app.local_update("owner".into(), Ok(Update::Snapshot(Snapshot {
            drafts: vec![Draft { thread_id: "A".into(), text: "đang viết".into(), ..Default::default() }],
            ..Default::default()
        })));
        assert_eq!(app.input_message, "đang viết");
        assert_eq!(app.productivity.failed["A"][0].text, "cần khôi phục");
    }

    #[test]
    fn closed_attachment_queue_keeps_pasted_image_and_caption() {
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        app.input_message = "Ảnh thử".into();
        let texture = ctx.load_texture(
            "fixture",
            egui::ColorImage::new([1, 1], Color32::WHITE),
            TextureOptions::NEAREST,
        );
        app.pending_clipboard_image = Some(("fixture.png".into(), 1, 1, texture));
        app.enqueue_pending_files(None, "A", true);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        drop(rx);
        app.enqueue_pending_files(Some(&tx), "A", true);
        assert_eq!(app.input_message, "Ảnh thử");
        assert!(app.pending_clipboard_image.is_some());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.enqueue_pending_files(Some(&tx), "A", true);
        assert!(app.input_message.is_empty());
        assert!(app.pending_clipboard_image.is_none());
        let WorkerCmd::PickAndSendAttachment { caption, to_id, .. } = rx.try_recv().unwrap() else {
            panic!("expected queued image");
        };
        assert_eq!(caption, "Ảnh thử");
        assert_eq!(to_id, "A");
    }

    #[test]
    fn closed_queue_and_mid_frame_switch_keep_unsent_reply() {
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx);
        app.input_message = "  Xin chào 👋  ".into();
        app.replying_to = Some(ChatMessage { id: "reply".into(), ..Default::default() });
        let member = crate::chat::MentionPick { uid: "member".into(), name: "Lan".into() };
        app.reply_auto_mention = Some(member.clone());
        app.composer_mentions.push(member);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        drop(rx);
        app.enqueue_composer(Some(&tx), "A", true);
        assert_eq!(app.input_message, "  Xin chào 👋  ");
        assert_eq!(app.replying_to.as_ref().unwrap().id, "reply");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.selected_thread_index = 1;
        app.enqueue_composer(Some(&tx), "B", true);
        assert!(rx.try_recv().is_err());
        app.selected_thread_index = 0;
        app.enqueue_composer(Some(&tx), "A", true);
        assert!(app.input_message.is_empty());
        assert!(app.replying_to.is_none());
        let WorkerCmd::SendMessage { draft, text, .. } = rx.try_recv().unwrap() else {
            panic!("expected queued reply");
        };
        assert_eq!(draft.text, "  Xin chào 👋  ");
        assert_eq!(draft.reply.as_ref().unwrap().id, "reply");
        assert_eq!(draft.mentions.len(), 1);
        assert_eq!(draft.auto_mention.as_ref(), draft.mentions.first());
        assert_eq!(text, "Xin chào 👋");
    }
}
