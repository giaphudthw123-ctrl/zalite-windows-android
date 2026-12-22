//! User-triggered document text viewer; no network or extraction runs on the UI thread.
use super::*;
static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
#[derive(Default)]
pub(super) struct State {
    pub generation: u64,
    pub loading: bool,
    pub text: String,
    pub error: Option<String>,
    title: String,
    key: String,
    url: String,
    account: String,
    open: bool,
}

#[cfg(test)]
impl State {
    pub(super) fn open_key(&self) -> Option<&str> {
        self.open.then_some(self.key.as_str())
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct DownloadedAttachments(Vec<(String, std::path::PathBuf)>);

impl DownloadedAttachments {
    fn path(&self, key: &str) -> Option<&std::path::Path> {
        self.0
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, path)| path.as_path())
    }

    pub(super) fn remember(&mut self, key: String, path: std::path::PathBuf) {
        self.0.retain(|(id, _)| id != &key);
        self.0.truncate(511);
        self.0.insert(0, (key, path));
    }
}

pub(super) fn attachment_key(account: &str, thread: &str, message: &str, url: &str) -> String {
    use sha2::{Digest, Sha256};

    let identity = if message.is_empty() { url } else { message };
    let mut hash = Sha256::new();
    for field in [account, thread, identity] {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileAction {
    Reveal,
    Download,
}

pub(super) fn file_actions(ui: &mut egui::Ui, can_download: bool) -> Option<FileAction> {
    let mut action = None;
    for (kind, label, enabled) in [
        (FileAction::Reveal, "Mở thư mục chứa tệp", true),
        (FileAction::Download, "Tải tệp", can_download),
    ] {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::splat(30.0),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            Rounding::same(5.0),
            visuals.weak_bg_fill,
            visuals.bg_stroke,
        );
        let color = if enabled {
            visuals.fg_stroke.color
        } else {
            ui.visuals().weak_text_color()
        };
        match kind {
            FileAction::Reveal => draw_lucide_icon(
                ui.painter(),
                rect.center(),
                lucide::FOLDER_OPEN,
                16.0,
                color,
            ),
            FileAction::Download => {
                let c = rect.center();
                let pen = Stroke::new(1.4_f32, color);
                ui.painter()
                    .line_segment([c - Vec2::new(0.0, 7.0), c + Vec2::new(0.0, 3.0)], pen);
                ui.painter().add(egui::Shape::line(
                    vec![
                        c + Vec2::new(-4.0, -1.0),
                        c + Vec2::new(0.0, 3.0),
                        c + Vec2::new(4.0, -1.0),
                    ],
                    pen,
                ));
                ui.painter()
                    .line_segment([c + Vec2::new(-6.0, 7.0), c + Vec2::new(6.0, 7.0)], pen);
            }
        }
        if response.on_hover_text(label).clicked() && enabled {
            action = Some(kind);
        }
    }
    action
}

impl ZaloGuiApp {
    pub(super) fn handle_attachment_action(
        &mut self,
        ctx: &egui::Context,
        action: FileAction,
        key: String,
        url: String,
        name: String,
    ) {
        match action {
            FileAction::Download => {
                if url.is_empty() || !self.pending_attachment_downloads.insert(key.clone()) {
                    return;
                }
                let command = WorkerCmd::DownloadFile {
                    account: self.user_uin.clone(),
                    key: key.clone(),
                    url,
                    file_name: name,
                    download_dir: self.settings.download_dir.clone(),
                };
                #[cfg(test)]
                let sent = {
                    self.test_media_commands.push(command);
                    true
                };
                #[cfg(not(test))]
                let sent = WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok());
                if sent {
                    self.show_toast("Đang tải tệp…");
                } else {
                    self.pending_attachment_downloads.remove(&key);
                    self.show_toast("Chưa thể tải tệp. Hãy thử lại.");
                }
            }
            FileAction::Reveal => {
                let saved = self
                    .settings
                    .downloaded_attachments
                    .path(&key)
                    .map(std::path::Path::to_path_buf);
                let directory = worker::attachment_download_dir(&self.settings.download_dir);
                let tx = self.event_tx.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if open_attachment_location(saved.as_deref(), &directory).is_err() {
                        let _ = tx.send(GuiEvent::AttachmentLocationFailed(
                            "Không mở được thư mục tải tệp.".into(),
                        ));
                        ctx.request_repaint();
                    }
                });
            }
        }
    }

    pub(super) fn open_doc_preview(&mut self, key: String, url: String, name: String) {
        if self.doc_preview.open && self.doc_preview.loading && self.doc_preview.account == self.user_uin
            && self.doc_preview.key == key && self.doc_preview.url == url {
            return;
        }
        self.doc_preview.generation =
            NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.doc_preview.loading = true;
        self.doc_preview.text.clear();
        self.doc_preview.error = None;
        self.doc_preview.title = name.clone();
        self.doc_preview.key = key;
        self.doc_preview.url = url.clone();
        self.doc_preview.open = true;
        self.doc_preview.account = self.user_uin.clone();
        if let Some(tx) = WORKER_TX.get() {
            if tx
                .send(WorkerCmd::FetchDocPreview {
                    account: self.user_uin.clone(),
                    generation: self.doc_preview.generation,
                    url,
                    name,
                })
                .is_err()
            {
                self.doc_preview.loading = false;
                self.doc_preview.error = Some("Tác vụ nền chưa sẵn sàng.".into());
            }
        } else {
            self.doc_preview.loading = false;
            self.doc_preview.error = Some("Tác vụ nền chưa sẵn sàng.".into());
        }
    }
    #[cfg(any(test, feature = "ui-preview"))]
    pub(super) fn open_doc_preview_synthetic(
        &mut self,
        title: &str,
        url: &str,
        error: Option<&str>,
    ) {
        self.doc_preview.loading = false;
        self.doc_preview.text.clear();
        self.doc_preview.error = error.map(str::to_owned);
        self.doc_preview.title = title.to_owned();
        self.doc_preview.key = attachment_key(&self.user_uin, "synthetic", "doc-1", url);
        self.doc_preview.url = url.to_owned();
        self.doc_preview.open = true;
        self.doc_preview.account = self.user_uin.clone();
    }
    pub(super) fn render_doc_preview(&mut self, ctx: &egui::Context) {
        if self.doc_preview.account != self.user_uin {
            self.doc_preview.open = false;
            self.doc_preview.text.clear();
        }
        if !self.doc_preview.open {
            return;
        }
        let pal = self.cached_palette;
        let screen = ctx.screen_rect();
        let modal_w = (screen.width() - 48.0).clamp(360.0, 620.0);
        let modal_max_h = (screen.height() - 64.0).clamp(240.0, 680.0);
        let mut action = None;
        let pending = self
            .pending_attachment_downloads
            .contains(&self.doc_preview.key);
        let available = !self.doc_preview.url.is_empty() && !pending;
        let downloaded = self
            .settings
            .downloaded_attachments
            .path(&self.doc_preview.key)
            .is_some();
        let ext_badge = std::path::Path::new(&self.doc_preview.title)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.trim().to_ascii_uppercase())
            .filter(|e| !e.is_empty() && e.len() <= 5)
            .unwrap_or_else(|| "FILE".to_string());

        // Subtle modal backdrop matching hidden_chat / profile_editor modals.
        egui::Area::new(Id::new("document_preview_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::click());
                ui.painter()
                    .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(130));
            });

        let mut open = self.doc_preview.open;
        egui::Window::new("Tệp đính kèm")
            .id(Id::new("document_preview"))
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .default_width(modal_w)
            .min_width(modal_w)
            .max_width(modal_w)
            .max_height(modal_max_h)
            .order(egui::Order::Foreground)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                ui.visuals_mut().override_text_color = Some(pal.text_primary);
                ui.set_width((modal_w - 40.0).max(280.0));
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);

                // File identity card
                egui::Frame::none()
                    .fill(pal.bg_input)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let badge_bg = if ext_badge == "PDF" {
                                pal.danger.linear_multiply(0.22)
                            } else {
                                pal.primary.linear_multiply(0.20)
                            };
                            let badge_fg = if ext_badge == "PDF" {
                                pal.danger
                            } else {
                                pal.primary
                            };
                            let (badge_rect, _) =
                                ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
                            ui.painter().rect(
                                badge_rect,
                                Rounding::same(8.0),
                                badge_bg,
                                Stroke::new(1.0_f32, badge_fg.linear_multiply(0.45)),
                            );
                            ui.painter().text(
                                badge_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                &ext_badge,
                                FontId::proportional(11.5),
                                badge_fg,
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.doc_preview.title)
                                            .size(13.8)
                                            .color(pal.text_primary)
                                            .strong(),
                                    )
                                    .wrap(),
                                );
                                let status_text = if downloaded {
                                    "Đã tải xuống trên máy"
                                } else if pending {
                                    "Đang tải tệp xuống…"
                                } else if available {
                                    "Sẵn sàng tải xuống"
                                } else {
                                    "Tệp đính kèm"
                                };
                                let status_color = if downloaded {
                                    pal.accent_online
                                } else {
                                    pal.text_muted
                                };
                                ui.label(RichText::new(status_text).size(11.5).color(status_color));
                            });
                        });
                    });

                // Clean labeled action bar
                ui.horizontal_wrapped(|ui| {
                    let dl_label = if pending {
                        "Đang tải…"
                    } else if downloaded {
                        "Tải lại"
                    } else {
                        "Tải xuống"
                    };
                    let dl_btn = egui::Button::new(
                        RichText::new(dl_label)
                            .size(12.2)
                            .color(pal.accent_ink())
                            .strong(),
                    )
                    .fill(pal.primary)
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(96.0, 32.0));
                    if ui
                        .add_enabled(available, dl_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = Some(FileAction::Download);
                    }

                    let folder_btn = egui::Button::new(
                        icons::mixed_label(
                            ui,
                            RichText::new(format!("{} Mở thư mục", lucide::FOLDER_OPEN))
                                .size(12.2)
                                .color(pal.text_primary),
                        ),
                    )
                    .fill(pal.bg_input)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(114.0, 32.0));
                    if ui
                        .add(folder_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = Some(FileAction::Reveal);
                    }

                    if !self.doc_preview.text.is_empty() {
                        let copy_btn = egui::Button::new(
                            RichText::new("Sao chép nội dung")
                                .size(12.2)
                                .color(pal.text_primary),
                        )
                        .fill(pal.bg_input)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(124.0, 32.0));
                        if ui
                            .add(copy_btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.output_mut(|o| o.copied_text = self.doc_preview.text.clone());
                            self.show_toast("Đã sao chép nội dung tài liệu.");
                        }
                    }
                });

                ui.separator();

                // Preview body
                let body_max_h = (modal_max_h - 210.0).clamp(110.0, 440.0);
                if self.doc_preview.loading {
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(18.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Đang tải và đọc nội dung tài liệu…")
                                        .size(12.5)
                                        .color(pal.text_secondary),
                                );
                            });
                        });
                } else if self.doc_preview.error.is_some() {
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(16.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Chưa xem trước được tệp này trong ứng dụng. Bạn có thể bấm \"Tải xuống\" và mở bằng ứng dụng trên máy.",
                                    )
                                    .size(12.6)
                                    .color(pal.text_secondary),
                                )
                                .wrap(),
                            );
                        });
                } else {
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(12.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(body_max_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&self.doc_preview.text)
                                                .size(12.5)
                                                .color(pal.text_primary),
                                        )
                                        .selectable(true)
                                        .wrap(),
                                    );
                                });
                        });
                }
            });
        self.doc_preview.open = open && !ctx.input(|input| input.key_pressed(Key::Escape));
        if let Some(action) = action {
            self.handle_attachment_action(
                ctx,
                action,
                self.doc_preview.key.clone(),
                self.doc_preview.url.clone(),
                self.doc_preview.title.clone(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloaded_path_survives_settings_reload_and_signed_url_renewal() {
        let key = attachment_key(
            "account-1",
            "thread-1",
            "message-1",
            "https://test.zdn.vn/file?first",
        );
        let renewed = attachment_key(
            "account-1",
            "thread-1",
            "message-1",
            "https://test.zdn.vn/file?renewed",
        );
        let another_account = attachment_key(
            "account-2",
            "thread-1",
            "message-1",
            "https://test.zdn.vn/file?renewed",
        );
        let mut settings = AppSettings::default();
        let path = std::path::PathBuf::from("Hóa học (1).pdf");
        settings.downloaded_attachments.remember(key, path.clone());
        let reloaded: AppSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(
            reloaded.downloaded_attachments.path(&renewed),
            Some(path.as_path())
        );
        assert_eq!(reloaded.downloaded_attachments.path(&another_account), None);
    }

    #[test]
    fn attachment_buttons_route_clicks_and_keep_folder_available_without_download() {
        for (enabled, index, expected) in [
            (true, 0, Some(FileAction::Reveal)),
            (true, 1, Some(FileAction::Download)),
            (false, 0, Some(FileAction::Reveal)),
            (false, 1, None),
        ] {
            let ctx = egui::Context::default();
            setup_custom_fonts(&ctx);
            let mut clicked = None;
            let mut pos = Pos2::ZERO;
            for phase in 0..3 {
                let events = if phase == 0 {
                    Vec::new()
                } else {
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: phase == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                };
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                pos = ui.next_widget_position()
                                    + Vec2::new(
                                        15.0 + index as f32 * (30.0 + ui.spacing().item_spacing.x),
                                        15.0,
                                    );
                                clicked = file_actions(ui, enabled);
                            });
                        });
                    },
                );
            }
            assert_eq!(clicked, expected);
        }
    }

    #[test]
    fn doc_preview_window_is_centered_and_unclipped_in_viewport() {
        let ctx = egui::Context::default();
        setup_custom_fonts(&ctx);
        let mut app = ZaloGuiApp::test_stub(&ctx);
        app.user_uin = "900012345678901234".into();
        app.open_doc_preview_synthetic(
            "DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf",
            "https://example.zdn.vn/DAP_AN_DE_ON_TAP_HKI_HOA_11.pdf",
            Some("unsupported"),
        );
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        for _ in 0..3 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    app.render_doc_preview(ctx);
                },
            );
        }
        let rect = ctx
            .memory(|mem| mem.area_rect(Id::new("document_preview")))
            .expect("document_preview window must render");
        assert!(rect.left() >= 24.0, "left edge clipped: {rect:?}");
        assert!(
            rect.right() <= screen.right() - 24.0,
            "right edge clipped: {rect:?}"
        );
        assert!(rect.top() >= 24.0, "top edge clipped: {rect:?}");
        assert!(
            rect.bottom() <= screen.bottom() - 24.0,
            "bottom edge clipped: {rect:?}"
        );
        assert!(
            (rect.center().x - screen.center().x).abs() <= 4.0,
            "window not horizontally centered: {rect:?}"
        );
        assert!(
            (rect.center().y - screen.center().y).abs() <= 4.0,
            "window not vertically centered: {rect:?}"
        );
    }
}

fn open_attachment_location(
    saved: Option<&std::path::Path>,
    preferred: &std::path::Path,
) -> std::io::Result<()> {
    use std::process::Command;

    let saved = saved
        .filter(|path| path.is_file())
        .map(std::path::absolute)
        .transpose()?;
    if let Some(file) = &saved {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt as _;
            let mut selection = std::ffi::OsString::from("/select,\"");
            selection.push(file);
            selection.push("\"");
            return Command::new("explorer.exe")
                .raw_arg(selection)
                .spawn()
                .map(|_| ());
        }
        #[cfg(target_os = "macos")]
        return Command::new("open").arg("-R").arg(file).spawn().map(|_| ());
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        if let Some(parent) = file.parent() {
            return Command::new("xdg-open").arg(parent).spawn().map(|_| ());
        }
    }
    let dir = std::path::absolute(preferred)?;
    std::fs::create_dir_all(&dir)?;
    #[cfg(target_os = "windows")]
    let program = "explorer.exe";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    Command::new(program).arg(dir).spawn().map(|_| ())
}
