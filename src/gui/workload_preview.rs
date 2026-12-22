//! Synthetic sender and media fixtures for the native workload preview.

use super::*;
use crate::chat::poll::parse_poll_from_message;
use crate::media_resources::MediaError;
use crate::message_model::MessageKind;

const PHOTO_CHAT: &str = "workload-photos";
const BASE_TS: i64 = 1760000000000;
pub(super) const SWITCH_TARGET: &str = "preview_workload_switch";

fn message(index: i64, text: impl Into<String>) -> ChatMessage {
    ChatMessage {
        id: (100000 + index).to_string(),
        sender: "Linh".into(),
        text: text.into(),
        ts: BASE_TS + index * 1000,
        ..Default::default()
    }
}

fn photo_chat(messages: Vec<ChatMessage>) -> Thread {
    Thread {
        id: PHOTO_CHAT.into(),
        name: "Kho ảnh thử nghiệm".into(),
        is_group: true,
        messages,
        ..Default::default()
    }
}

impl ZaloGuiApp {
    pub(super) fn seed_workload_preview(&mut self, ctx: &egui::Context) {
        let switching = std::env::args().any(|arg| arg == "--switch-workload");
        let mut history = if switching {
            (-948..0).map(|index| message(index, format!("Tin lịch sử thử nghiệm {index}"))).collect()
        } else {
            Vec::new()
        };
        history.extend((0..52)
            .map(|index| ChatMessage {
                kind: MessageKind::Photo,
                link_url: Some(if index == 51 {
                    "https://f45-zpg-r.zdn.vn/fixture/workload-broken.jpg".into()
                } else {
                    format!("https://f45-zpg-r.zdn.vn/fixture/workload-{index}.jpg")
                }),
                link_thumb: (index >= 32).then(|| {
                    format!("https://f45-zpg-r.zdn.vn/fixture/fallback-{index}.jpg")
                }),
                ..message(index, format!("Ảnh thử nghiệm {index} · Tiếng Việt 🐧"))
            }));
        self.threads.push(photo_chat(history));

        let poll_message = ChatMessage {
            kind: MessageKind::System,
            wire_ref: crate::message_model::WireMessageRef::from_raw(&serde_json::json!({
                "msgType": "group.poll",
                "content": {
                    "poll_id": 3101,
                    "question": "Thử lựa chọn trong nhóm?",
                    "options": [
                        {"option_id": 1, "content": "Ảnh nhỏ", "votes": 0, "voted": false},
                        {"option_id": 2, "content": "Ảnh gốc", "votes": 0, "voted": false}
                    ]
                }
            })),
            ..message(3, "[Cuộc bình chọn]")
        };
        let poll = parse_poll_from_message(&poll_message);
        self.threads.push(Thread {
            id: "workload-poll".into(),
            name: "Bình chọn và đính kèm".into(),
            is_group: true,
            messages: vec![
                ChatMessage {
                    kind: MessageKind::File,
                    link_url: Some("https://fixture.zdn.vn/example.pdf".into()),
                    ..message(1, "example.pdf")
                },
                message(2, "https://example.invalid/preview"),
                poll_message,
            ],
            ..Default::default()
        });
        self.selected_thread_index = 1;
        self.info_drawer_open = true;

        let (worker, mut commands) = tokio::sync::mpsc::unbounded_channel();
        if WORKER_TX.set(worker).is_err() {
            return;
        }
        let events = self.event_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time().build().expect("fixture timer");
            let source = std::env::var_os("ZALITE_WORKLOAD_IMAGE")
                .and_then(|path| image::open(path).ok());
            if let Some(source) = &source {
                println!("preview-image-source {}x{}", source.width(), source.height());
            }
            let picture = |edge| {
                if let Some(source) = &source {
                    let rgba = source.resize(edge, edge, image::imageops::FilterType::Triangle).into_rgba8();
                    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba)
                } else {
                    egui::ColorImage::new([320, 180], Color32::from_rgb(83, 119, 160))
                }
            };
            let preview = picture(1280);
            let hd = picture(2048);
            let mut poll = poll;
            let mut sent = 0u64;
            while let Some(command) = commands.blocking_recv() {
                let event = match command {
                    WorkerCmd::FetchStickerImage { key, url, ticket } => {
                            let result = if !switching && url.ends_with("workload-broken.jpg") && !key.contains("_r") {
                            Err(MediaError::Timeout)
                        } else {
                            runtime.block_on(permits.clone().acquire_owned()).map(|permit| {
                                    let image = if key.starts_with("hd_") { hd.clone() } else { preview.clone() };
                                    media_cache::DecodedMedia::new(image, permit)
                            }).map_err(|_| MediaError::Timeout)
                        };
                        if key.starts_with("thumb_") {
                            println!("preview-thumbnail {key}");
                        }
                        GuiEvent::MediaImageFinished { key, ticket, result }
                    }
                    WorkerCmd::FetchChatPhoto { key, url, thumbnail, ticket } => {
                        let primary_bad = !switching && thumbnail.is_some();
                        let result = runtime.block_on(worker::recover_chat_photo(&url, thumbnail.as_deref(), |source, _| {
                            std::future::ready(if primary_bad && source == url {
                                Err(MediaError::Decoder)
                            } else {
                                Ok(())
                            })
                        }));
                        let result = result.and_then(|()| {
                            runtime.block_on(permits.clone().acquire_owned())
                                .map(|permit| media_cache::DecodedMedia::new(preview.clone(), permit))
                                .map_err(|_| MediaError::Cancelled)
                        });
                        if primary_bad {
                            println!("preview-photo-recovery key={key} success={}", result.is_ok());
                        }
                        GuiEvent::MediaImageFinished { key, ticket, result }
                    }
                    WorkerCmd::GroupPoll { owner_uid, request_id, poll_id, vote } => {
                        if let Some((_, choices)) = vote {
                            if let Some(detail) = &mut poll {
                                for option in &mut detail.options {
                                    option.voted = choices.contains(&option.option_id);
                                    option.votes = u64::from(option.voted);
                                }
                                detail.total_votes = u64::from(!choices.is_empty());
                            }
                        }
                        let result = poll.clone().filter(|p| p.poll_id.as_deref() == Some(poll_id.as_str()))
                            .ok_or_else(|| "Không tìm thấy bình chọn mẫu".into());
                        GuiEvent::GroupPollFinished { owner_uid, request_id, result }
                    }
                    WorkerCmd::SendMessage { owner_uid, epoch, to_id, text, .. } => {
                        sent += 1;
                        if events.send(GuiEvent::ComposerSent {
                            owner_uid,
                            epoch,
                            client_message_id: format!("fixture-{sent}"),
                            thread_id: to_id.clone(),
                            text,
                            msg_id: format!("preview-sent-{sent}"),
                            mentions: Vec::new(),
                        }).is_err() {
                            break;
                        }
                        println!("preview-send ack={sent}");
                        let ts = (crate::login::unix_now() * 1000) as i64 + 1;
                        GuiEvent::ThreadsUpdated(vec![Thread {
                            id: to_id,
                            messages: vec![ChatMessage {
                                id: format!("reply-{sent}"),
                                ts,
                                ..message(0, "Đã nhận tin nhắn thử nghiệm.")
                            }],
                            ..Default::default()
                        }])
                    }
                    WorkerCmd::PrepareAppQuit { .. } => GuiEvent::AppQuitPrepared(true),
                    _ => continue,
                };
                if events.send(event).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }

    /// Replay overlapping offline snapshots over the real event receiver.
    pub fn preview_catch_up(&self, ctx: &egui::Context) {
        for range in [52..652, 452..1000] {
            let thread = photo_chat(range.map(|n| message(n, format!("Tin tải bù thử nghiệm {n}"))).collect());
            let _ = self.event_tx.send(GuiEvent::ThreadsHydrated(vec![thread]));
        }
        ctx.request_repaint();
    }

    /// Report the current timeline window to the synthetic benchmark.
    pub fn preview_timeline_limit(&self) -> usize {
        self.chat_render_window.1
    }

    /// Select a synthetic sidebar row through the same click handler as a real click.
    pub fn preview_switch(&self, ctx: &egui::Context, switch: usize) {
        let thread = if switch % 2 == 0 { "preview-thread" } else { PHOTO_CHAT };
        ctx.data_mut(|data| data.insert_temp(Id::new(SWITCH_TARGET), thread.to_owned()));
    }

    /// Report which synthetic chat the sidebar handler selected.
    pub fn preview_active_thread(&self) -> &str {
        self.threads.get(self.selected_thread_index).map_or("", |thread| &thread.id)
    }
}
