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
                if WORKER_TX.get().is_some_and(|tx| {
                    tx.send(WorkerCmd::DownloadFile {
                        account: self.user_uin.clone(),
                        key: key.clone(),
                        url,
                        file_name: name,
                        download_dir: self.settings.download_dir.clone(),
                    })
                    .is_ok()
                }) {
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
    pub(super) fn render_doc_preview(&mut self, ctx: &egui::Context) {
        if self.doc_preview.account != self.user_uin {
            self.doc_preview.open = false;
            self.doc_preview.text.clear();
        }
        if !self.doc_preview.open {
            return;
        }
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
        egui::Window::new("Tệp đính kèm")
            .id(Id::new("document_preview"))
            .open(&mut self.doc_preview.open)
            .collapsible(false)
            .default_width(650.0)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                ui.strong(&self.doc_preview.title);
                ui.horizontal_wrapped(|ui| {
                    action = file_actions(ui, available);
                    if downloaded {
                        ui.label("Đã tải xuống");
                    } else if pending {
                        ui.label("Đang tải tệp…");
                    }
                    if !self.doc_preview.text.is_empty() && ui.button("Sao chép nội dung").clicked()
                    {
                        ui.output_mut(|o| o.copied_text = self.doc_preview.text.clone());
                    }
                });
                ui.separator();
                if self.doc_preview.loading {
                    ui.spinner();
                    ui.label("Đang tải và đọc tài liệu…");
                } else if self.doc_preview.error.is_some() {
                    ui.label("Chưa xem trước được tệp này. Bạn có thể tải xuống và mở trên máy.");
                } else {
                    egui::ScrollArea::both().max_height(600.0).show(ui, |ui| {
                        ui.add(
                            egui::Label::new(&self.doc_preview.text)
                                .selectable(true)
                                .wrap(),
                        );
                    });
                }
            });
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
