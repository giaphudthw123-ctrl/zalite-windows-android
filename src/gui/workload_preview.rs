//! Synthetic sender and media fixtures for the native workload preview.

use super::*;
use crate::chat::poll::parse_poll_from_message;
use crate::media_resources::MediaError;
use crate::message_model::MessageKind;

const PHOTO_CHAT: &str = "workload-photos";
const BASE_TS: i64 = 1760000000000;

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
        let photos = (0..52)
            .map(|index| ChatMessage {
                kind: MessageKind::Photo,
                link_url: Some(if index == 51 {
                    "https://f45-zpg-r.zdn.vn/fixture/workload-broken.jpg".into()
                } else {
                    format!("https://f45-zpg-r.zdn.vn/fixture/workload-{index}.jpg")
                }),
                ..message(index, format!("Ảnh thử nghiệm {index} · Tiếng Việt 🐧"))
            })
            .collect();
        self.threads.push(photo_chat(photos));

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
            let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(128));
            let mut poll = poll;
            let mut sent = 0u64;
            while let Some(command) = commands.blocking_recv() {
                let event = match command {
                    WorkerCmd::FetchStickerImage { key, url, ticket } => {
                        let result = if url.ends_with("workload-broken.jpg") && !key.contains("_r") {
                            Err(MediaError::Timeout)
                        } else {
                            permits.clone().try_acquire_owned().map(|permit| {
                                let image = egui::ColorImage::new([320, 180], Color32::from_rgb(83, 119, 160));
                                media_cache::DecodedMedia::new(image, permit)
                            }).map_err(|_| MediaError::Timeout)
                        };
                        if key.starts_with("thumb_") {
                            println!("preview-thumbnail {key}");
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
                    WorkerCmd::SendMessage { to_id, text, .. } => {
                        sent += 1;
                        if events.send(GuiEvent::MessageSent {
                            client_message_id: format!("fixture-{sent}"),
                            thread_id: to_id.clone(),
                            text,
                            msg_id: String::new(),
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
}
