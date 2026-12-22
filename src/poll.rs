//! Zalo group poll (`group.poll`, archive type 26) parsing and detail fetch.
//!
//! Protocol shape per `ctdoteam1110/ctdozlite` (`docs/re-notes/43_group_poll_vote_notice.md:11-23`,
//! `docs/re-notes/44_group_poll.md:36-74`, `src/poll.rs:14-204`) and `RFS-ADRENO/zca-js`
//! (`src/apis/getPollDetail.ts:8-33`).

use crate::chat::ChatMessage;
use crate::session::Session;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One option row inside a group poll card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOption {
    pub option_id: i64,
    pub content: String,
    pub votes: u64,
    pub voted: bool,
}

/// Structured view of a `group.poll` message or hydrated poll detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollCardData {
    pub poll_id: Option<String>,
    pub question: String,
    pub action: String,
    pub actor: String,
    pub notice_text: String,
    pub options: Vec<PollOption>,
    pub total_votes: u64,
    pub is_anonymous: bool,
    pub closed: bool,
    #[serde(default)]
    pub allow_multi_choices: bool,
    #[serde(default)]
    pub hide_vote_preview: bool,
}

/// Local ordering of confirmed selections for a single message across history replays.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PollConfirmation {
    revision: u64,
    detail: PollCardData,
}

pub(crate) fn confirm_message(msg: &mut ChatMessage, detail: &PollCardData) -> bool {
    let Some(id) = detail.poll_id.as_deref().filter(|id| id.parse::<i64>().is_ok_and(|v| v > 0))
        else { return false };
    if matches!(msg.id.trim(), "" | "0") { return false; }
    let Some(current) = parse_poll_from_message(msg) else { return false; };
    if current.poll_id.as_deref() != Some(id) || (current.closed && !detail.closed) {
        return false;
    }
    let mut detail = detail.clone();
    detail.hide_vote_preview |= current.hide_vote_preview;
    detail.is_anonymous |= current.is_anonymous;
    if msg.confirmed_poll.as_ref().is_some_and(|saved| saved.detail == detail) {
        return false;
    }
    let revision = msg.confirmed_poll.as_ref().map_or(1, |old| old.revision.saturating_add(1));
    msg.confirmed_poll = Some(Box::new(PollConfirmation { revision, detail }));
    true
}

pub(crate) fn restore_confirmation(msg: &mut ChatMessage, source: &ChatMessage) -> bool {
    let Some(saved) = source.confirmed_poll.as_ref() else { return false; };
    if msg.id != source.id || matches!(msg.id.trim(), "" | "0")
        || msg.confirmed_poll.as_ref().is_some_and(|old| old.revision >= saved.revision)
        || saved.detail.poll_id.is_none()
        || !parse_notice(msg).is_some_and(|notice| notice.poll_id == saved.detail.poll_id)
    {
        return false;
    }
    msg.confirmed_poll = Some(saved.clone());
    true
}

fn value_as_string(v: Option<&Value>) -> Option<String> {
    let v = v?;
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn value_as_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"),
        _ => false,
    }
}

fn value_as_u64(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn parse_json_object(v: &Value) -> Option<Value> {
    match v {
        Value::Object(_) => Some(v.clone()),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                serde_json::from_str::<Value>(trimmed).ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_poll_options(raw: Option<&Value>) -> Vec<PollOption> {
    let Some(arr) = raw.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            if let Some(text) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                out.push(PollOption {
                    option_id: 0,
                    content: text.to_string(),
                    votes: 0,
                    voted: false,
                });
            }
            continue;
        };
        let option_id = obj
            .get("option_id")
            .or_else(|| obj.get("optionId"))
            .or_else(|| obj.get("id"))
            .and_then(|v| match v {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().parse::<i64>().ok(),
                _ => None,
            })
            .unwrap_or_default();
        let Some(content) = value_as_string(
            obj.get("content")
                .or_else(|| obj.get("text"))
                .or_else(|| obj.get("title"))
                .or_else(|| obj.get("name")),
        ) else {
            continue;
        };
        let votes = value_as_u64(
            obj.get("votes")
                .or_else(|| obj.get("voteCount"))
                .or_else(|| obj.get("numVote")),
        )
        .or_else(|| {
            obj.get("voters")
                .and_then(Value::as_array)
                .map(|a| a.len() as u64)
        })
        .unwrap_or(0);
        let voted = value_as_bool(obj.get("voted").or_else(|| obj.get("isVoted")));
        out.push(PollOption {
            option_id,
            content,
            votes,
            voted,
        });
    }
    out
}

/// Format Zalo's `params.msg.vi` template (`%1$s` = actor, `%2$s` = question) into a clean
/// Vietnamese notice string.
pub fn format_poll_notice(
    template: Option<&str>,
    action: &str,
    actor: &str,
    question: &str,
) -> String {
    let clean_actor = if actor.trim().is_empty() {
        "Thành viên"
    } else {
        actor.trim()
    };
    let clean_question = question.trim();
    if let Some(tpl) = template.map(str::trim).filter(|s| !s.is_empty()) {
        let rendered = tpl
            .replace("%1$s", clean_actor)
            .replace("%2$s", clean_question)
            .replace("%s", clean_question);
        let trimmed = rendered.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if clean_question.is_empty() {
        match action {
            "create" => format!("{clean_actor} đã tạo một cuộc bình chọn"),
            "lock" | "close" => format!("{clean_actor} đã đóng cuộc bình chọn"),
            _ => format!("{clean_actor} đã cập nhật cuộc bình chọn"),
        }
    } else {
        match action {
            "create" => format!("{clean_actor} đã tạo bình chọn: {clean_question}"),
            "lock" | "close" => format!("{clean_actor} đã đóng bình chọn: {clean_question}"),
            _ => format!("{clean_actor} đã cập nhật cuộc bình chọn: {clean_question}"),
        }
    }
}

/// Parse a `group.poll` wire/content payload (`content` JSON object or string) into `PollCardData`.
pub fn parse_poll_payload(content_val: &Value, fallback_actor: &str) -> Option<PollCardData> {
    let content_obj = parse_json_object(content_val)?;
    let params_obj = content_obj
        .get("params")
        .and_then(parse_json_object)
        .unwrap_or_else(|| content_obj.clone());

    let poll_id = value_as_string(
        params_obj
            .get("pollId")
            .or_else(|| params_obj.get("poll_id"))
            .or_else(|| content_obj.get("pollId"))
            .or_else(|| content_obj.get("poll_id")),
    );
    let action = value_as_string(
        content_obj
            .get("action")
            .or_else(|| params_obj.get("action")),
    )
    .unwrap_or_else(|| "vote".to_string());
    let actor = value_as_string(
        params_obj
            .get("dName")
            .or_else(|| params_obj.get("creatorName"))
            .or_else(|| params_obj.get("creator"))
            .or_else(|| content_obj.get("dName")),
    )
    .unwrap_or_else(|| fallback_actor.trim().to_string());
    let question = value_as_string(
        params_obj
            .get("question")
            .or_else(|| content_obj.get("question"))
            .or_else(|| content_obj.get("title")),
    )
    .unwrap_or_default();
    let options = parse_poll_options(
        params_obj
            .get("options")
            .or_else(|| content_obj.get("options")),
    );
    let template = params_obj
        .pointer("/msg/vi")
        .and_then(Value::as_str)
        .or_else(|| params_obj.pointer("/msg/en").and_then(Value::as_str));

    if poll_id.is_none() && question.is_empty() && options.is_empty() && template.is_none() {
        return None;
    }

    let total_votes = value_as_u64(
        params_obj
            .get("num_vote")
            .or_else(|| params_obj.get("numVote"))
            .or_else(|| params_obj.get("totalVote"))
            .or_else(|| params_obj.get("totalVotes"))
            .or_else(|| content_obj.get("num_vote")),
    )
    .unwrap_or_else(|| options.iter().map(|o| o.votes).fold(0, u64::saturating_add));
    let is_anonymous = value_as_bool(
        params_obj
            .get("isAnonymous")
            .or_else(|| params_obj.get("is_anonymous"))
            .or_else(|| content_obj.get("isAnonymous")),
    );
    let closed = value_as_bool(
        params_obj
            .get("closed")
            .or_else(|| params_obj.get("isClosed"))
            .or_else(|| content_obj.get("closed")),
    ) || matches!(action.as_str(), "lock" | "close");

    let notice_text = format_poll_notice(template, &action, &actor, &question);

    Some(PollCardData {
        poll_id,
        question,
        action,
        actor,
        notice_text,
        options,
        total_votes,
        is_anonymous,
        closed,
        allow_multi_choices: value_as_bool(params_obj.get("allow_multi_choices")),
        hide_vote_preview: value_as_bool(params_obj.get("is_hide_vote_preview")),
    })
}

/// Classify an archive poll only when its content includes a stable poll ID.
pub(crate) fn has_archive_poll_payload(content: &Value) -> bool {
    parse_poll_payload(content, "").is_some_and(|poll| poll.poll_id.is_some())
}

/// Extract structured poll data from a `ChatMessage`, including repairing cached rows that were
/// previously stored with `text == "[Hình ảnh]"` while preserving `wire_ref.original_type == "group.poll"`.
pub fn parse_poll_from_message(msg: &ChatMessage) -> Option<PollCardData> {
    let notice = parse_notice(msg)?;
    if let Some(saved) = msg.confirmed_poll.as_ref().filter(|saved| {
        notice.poll_id.is_some() && notice.poll_id == saved.detail.poll_id
    }) {
        let mut detail = saved.detail.clone();
        detail.closed |= notice.closed;
        detail.hide_vote_preview |= notice.hide_vote_preview;
        detail.is_anonymous |= notice.is_anonymous;
        return Some(detail);
    }
    Some(notice)
}

fn parse_notice(msg: &ChatMessage) -> Option<PollCardData> {
    if matches!(msg.kind, crate::message_model::MessageKind::Recall | crate::message_model::MessageKind::Delete) {
        return None;
    }
    let wire_type = msg.wire_ref.original_type.as_ref()
        .or_else(|| msg.wire_ref.fields.get("msgType"))?;
    let named_poll = wire_type.as_str().is_some_and(|ty| ty.eq_ignore_ascii_case("group.poll"));
    let archive_poll = wire_type.as_i64() == Some(26) || wire_type.as_str() == Some("26");
    if !named_poll && !archive_poll {
        return None;
    }

    let fields = &msg.wire_ref.fields;
    let wire_content = fields.get("content")
        .or_else(|| fields.get("message").map(|value| value.get("content").unwrap_or(value)))
        .or_else(|| fields.get("msg"));
    for content in [wire_content, msg.history_source.as_ref()].into_iter().flatten() {
        if let Some(poll) = parse_poll_payload(content, &msg.sender) {
            if named_poll || poll.poll_id.is_some() {
                return Some(poll);
            }
        }
    }
    if named_poll {
        let trimmed = msg.text.trim();
        let question = if !trimmed.is_empty() && trimmed != "[Hình ảnh]" && trimmed != "[Bình chọn]"
        {
            trimmed.to_string()
        } else {
            String::new()
        };
        let notice_text = format_poll_notice(None, "vote", &msg.sender, &question);
        return Some(PollCardData {
            poll_id: None,
            question,
            action: "vote".to_string(),
            actor: msg.sender.clone(),
            notice_text,
            options: Vec::new(),
            total_votes: 0,
            is_anonymous: false,
            closed: false,
            allow_multi_choices: false,
            hide_vote_preview: false,
        });
    }
    None
}

/// Fetch authoritative options for a group poll.
///
/// # Errors
/// Returns an error if the request fails or the response does not match the poll.
pub async fn fetch_poll_detail(s: &Session, poll_id: &str) -> Result<PollCardData> {
    let id = poll_id.parse::<i64>()?;
    anyhow::ensure!(id > 0, "Mã bình chọn không hợp lệ");
    let body = json!({"poll_id": id, "imei": s.imei});
    let enc = s.encoded_params(&body)?;
    let host = poll_host(s)?;
    let url = format!("{host}/api/poll/detail?{}", s.common_params());
    let response = s.post_form(&url, format!("params={enc}")).await?;
    let data = poll_response_data(s, response).await?;
    let poll = parse_poll_payload(&data, "").ok_or_else(|| anyhow::anyhow!("Dữ liệu bình chọn không hợp lệ"))?;
    anyhow::ensure!(poll.poll_id.as_deref() == Some(poll_id), "Phản hồi thuộc bình chọn khác");
    Ok(poll)
}

/// Return the complete set of selected IDs after toggling an authoritative option.
pub(crate) fn toggled_option_ids(poll: &PollCardData, option_id: i64) -> Option<Vec<i64>> {
    if poll.closed || option_id <= 0 {
        return None;
    }
    let choice = poll.options.iter().find(|option| option.option_id == option_id)?;
    let mut selected: Vec<_> = poll.options.iter()
        .filter(|opt| poll.allow_multi_choices && opt.voted && opt.option_id > 0 && opt.option_id != option_id)
        .map(|opt| opt.option_id)
        .collect();
    if !choice.voted {
        selected.push(option_id);
    }
    Some(selected)
}

/// Replace the chosen options for this poll and apply the option counts returned by Zalo.
///
/// # Errors
/// Returns an error if the request fails or has no authoritative option list.
pub(crate) async fn vote_in_poll(s: &Session, mut poll: PollCardData, option_ids: Vec<i64>) -> Result<PollCardData> {
    let id = poll.poll_id.as_deref().and_then(|id| id.parse::<i64>().ok()).filter(|id| *id > 0)
        .ok_or_else(|| anyhow::anyhow!("Mã bình chọn không hợp lệ"))?;
    let body = json!({"poll_id": id, "option_ids": option_ids, "imei": s.imei});
    let params = s.encoded_params(&body)?;
    let host = poll_host(s)?;
    let url = format!("{host}/api/poll/vote?{}&params={params}", s.common_params());
    let response = s.get(&url).await?;
    let data = poll_response_data(s, response).await?;
    let options = parse_poll_options(data.get("options"));
    anyhow::ensure!(!options.is_empty() && options.iter().all(|option| option.option_id > 0), "Phản hồi bình chọn thiếu phương án");
    let was_joined = poll.options.iter().any(|option| option.voted);
    let is_joined = options.iter().any(|option| option.voted);
    poll.total_votes = value_as_u64(data.get("num_vote")).unwrap_or_else(|| match (was_joined, is_joined) {
        (false, true) => poll.total_votes.saturating_add(1),
        (true, false) => poll.total_votes.saturating_sub(1),
        _ => poll.total_votes,
    });
    poll.options = options;
    Ok(poll)
}

fn poll_host(s: &Session) -> Result<&str> {
    anyhow::ensure!(s.login.is_some(), "Chưa đăng nhập");
    let host = if !s.domains.group.is_empty() {
        s.domains.group.trim_end_matches('/')
    } else {
        crate::endpoints::service("group")
            .ok_or_else(|| anyhow::anyhow!("Thiếu máy chủ nhóm trong endpoints.rs"))?
    };
    Ok(host)
}

async fn poll_response_data(s: &Session, resp: Value) -> Result<Value> {
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64).filter(|code| *code != 0) {
        anyhow::bail!("Máy chủ từ chối yêu cầu bình chọn (mã {code})");
    }
    Ok(dec.get("data").cloned().unwrap_or(dec))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message_model::WireMessageRef;

    #[test]
    fn parses_live_group_poll_notice_with_empty_href_and_thumb() {
        let raw = json!({
            "msgId": "poll-msg-1",
            "msgType": "group.poll",
            "uidFrom": "12345",
            "dName": "Nguyễn Hoàng Hải Đăng",
            "content": {
                "action": "create",
                "href": "",
                "thumb": "",
                "title": "",
                "description": "",
                "params": r#"{"pollId":998877,"question":"Đi ăn liên hoan thứ 7?","dName":"Nguyễn Hoàng Hải Đăng","isAnonymous":false,"msg":{"vi":"%1$s đã tạo bình chọn: %2$s"}}"#
            }
        });
        let msg = ChatMessage {
            id: "poll-msg-1".into(),
            sender: "Nguyễn Hoàng Hải Đăng".into(),
            text: "[Hình ảnh]".into(), // simulates legacy cached bad row
            wire_ref: WireMessageRef::from_raw(&raw),
            ..Default::default()
        };
        let poll = parse_poll_from_message(&msg).expect("should parse group.poll");
        assert_eq!(poll.poll_id.as_deref(), Some("998877"));
        assert_eq!(poll.question, "Đi ăn liên hoan thứ 7?");
        assert_eq!(
            poll.notice_text,
            "Nguyễn Hoàng Hải Đăng đã tạo bình chọn: Đi ăn liên hoan thứ 7?"
        );
        assert!(!poll.is_anonymous);
        assert!(!poll.closed);
    }

    #[test]
    fn parses_hydrated_poll_with_options_and_vote_counts() {
        let raw = json!({
            "msgId": "poll-msg-2",
            "msgType": "group.poll",
            "dName": "Minh Đức",
            "content": {
                "poll_id": 5566,
                "question": "Chọn địa điểm họp nhóm",
                "num_vote": 7,
                "is_anonymous": true,
                "closed": false,
                "options": [
                    { "option_id": 1, "content": "Tham gia", "votes": 5, "voted": true },
                    { "option_id": 2, "content": "Maybe", "votes": 2, "voted": false }
                ]
            }
        });
        let msg = ChatMessage {
            id: "poll-msg-2".into(),
            sender: "Minh Đức".into(),
            wire_ref: WireMessageRef::from_raw(&raw),
            ..Default::default()
        };
        let poll = parse_poll_from_message(&msg).expect("should parse hydrated poll");
        assert_eq!(poll.question, "Chọn địa điểm họp nhóm");
        assert_eq!(poll.options.len(), 2);
        assert_eq!(poll.options[0].content, "Tham gia");
        assert_eq!(poll.options[0].votes, 5);
        assert!(poll.options[0].voted);
        assert_eq!(poll.options[1].votes, 2);
        assert_eq!(poll.total_votes, 7);
        assert!(poll.is_anonymous);
    }

    #[test]
    fn non_poll_message_returns_none() {
        let msg = ChatMessage {
            id: "txt-1".into(),
            text: "Xin chào".into(),
            ..Default::default()
        };
        assert!(parse_poll_from_message(&msg).is_none());
    }

    #[test]
    fn photo_and_link_titles_do_not_become_poll_questions() {
        for wire_type in [json!("chat.photo"), json!("chat.webcontent"), json!(26)] {
            let raw = json!({
                "msgType": wire_type,
                "content": { "title": "@Bạn gửi ảnh nhé 🇻🇳", "href": "https://example.test/image.jpg" }
            });
            let message = ChatMessage {
                wire_ref: WireMessageRef::from_raw(&raw),
                text: "@Bạn gửi ảnh nhé 🇻🇳".into(),
                ..Default::default()
            };
            assert!(parse_poll_from_message(&message).is_none(), "{wire_type}");
        }
    }

    #[test]
    fn archive_poll_requires_a_poll_id_in_its_payload() {
        let raw = json!({ "msgType": 26, "content": { "pollId": 77, "title": "Món ăn?" } });
        let message = ChatMessage {
            wire_ref: WireMessageRef::from_raw(&raw),
            ..Default::default()
        };
        assert_eq!(parse_poll_from_message(&message).and_then(|p| p.poll_id).as_deref(), Some("77"));
    }

    #[test]
    fn toggles_only_real_option_ids_and_preserves_other_multi_choice_votes() {
        let mut poll = parse_poll_payload(&json!({
            "poll_id": 77, "question": "Ăn gì?", "allow_multi_choices": true, "num_vote": 2,
            "options": [
                {"option_id": 4, "content": "Bún", "votes": 2, "voted": true},
                {"option_id": 8, "content": "Phở", "votes": 2},
                {"content": "Thiếu ID"}
            ]
        }), "").expect("fixture poll");
        assert_eq!(poll.total_votes, 2);
        assert_eq!(toggled_option_ids(&poll, 8), Some(vec![4, 8]));
        assert_eq!(toggled_option_ids(&poll, 4), Some(vec![]));
        assert_eq!(toggled_option_ids(&poll, 0), None);
        poll.allow_multi_choices = false;
        assert_eq!(toggled_option_ids(&poll, 8), Some(vec![8]));
        poll.closed = true;
        assert_eq!(toggled_option_ids(&poll, 8), None);
    }
}
