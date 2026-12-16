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
    for (idx, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            if let Some(text) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                out.push(PollOption {
                    option_id: idx as i64 + 1,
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
            .unwrap_or(idx as i64 + 1);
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

    let options_vote_sum: u64 = options.iter().map(|o| o.votes).sum();
    let total_votes = value_as_u64(
        params_obj
            .get("num_vote")
            .or_else(|| params_obj.get("numVote"))
            .or_else(|| params_obj.get("totalVote"))
            .or_else(|| params_obj.get("totalVotes"))
            .or_else(|| content_obj.get("num_vote")),
    )
    .unwrap_or(options_vote_sum)
    .max(options_vote_sum);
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
    })
}

/// Extract structured poll data from a `ChatMessage`, including repairing cached rows that were
/// previously stored with `text == "[Hình ảnh]"` while preserving `wire_ref.original_type == "group.poll"`.
pub fn parse_poll_from_message(msg: &ChatMessage) -> Option<PollCardData> {
    let is_poll_type = msg
        .wire_ref
        .original_type
        .as_ref()
        .is_some_and(|v| match v {
            Value::String(s) => s.eq_ignore_ascii_case("group.poll") || s == "26",
            Value::Number(n) => n.as_i64() == Some(26),
            _ => false,
        })
        || msg
            .wire_ref
            .fields
            .get("msgType")
            .and_then(|v| match v {
                Value::String(s) => Some(s.eq_ignore_ascii_case("group.poll") || s == "26"),
                Value::Number(n) => Some(n.as_i64() == Some(26)),
                _ => None,
            })
            .unwrap_or(false);

    if let Some(src) = msg.history_source.as_ref() {
        if let Some(poll) = parse_poll_payload(src, &msg.sender) {
            return Some(poll);
        }
    }
    if let Some(content) = msg.wire_ref.fields.get("content") {
        if let Some(poll) = parse_poll_payload(content, &msg.sender) {
            return Some(poll);
        }
    }
    if is_poll_type {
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
        });
    }
    None
}

/// Fetch full poll detail (`GET {group}/api/poll/detail`) through Zalo's standard encrypted
/// request pipeline (`ParamCipher v2` + `signkey` + session cookies).
pub async fn fetch_poll_detail(s: &Session, poll_id: &str) -> Result<PollCardData> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean_id = poll_id.trim();
    if clean_id.is_empty() {
        anyhow::bail!("Thiếu mã bình chọn");
    }
    let poll_id_val = clean_id
        .parse::<i64>()
        .map(|n| json!(n))
        .unwrap_or_else(|_| json!(clean_id));
    let body = json!({
        "poll_id": poll_id_val,
        "imei": s.imei,
    });
    let enc = s.encoded_params(&body)?;
    let host = if !s.domains.group.is_empty() {
        s.domains.group.trim_end_matches('/')
    } else {
        crate::endpoints::service("group")
            .ok_or_else(|| anyhow::anyhow!("Thiếu máy chủ nhóm trong endpoints.rs"))?
    };
    let url = format!("{host}/api/poll/detail?{}&params={enc}", s.common_params());
    let resp = s.get(&url).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = dec
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("Không thể tải chi tiết bình chọn");
            anyhow::bail!("{msg} (mã {code})");
        }
    }
    let data = dec.get("data").unwrap_or(&dec);
    parse_poll_payload(data, "").ok_or_else(|| anyhow::anyhow!("Dữ liệu bình chọn không hợp lệ"))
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
}
