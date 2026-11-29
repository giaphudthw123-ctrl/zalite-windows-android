//! Process-owned, bounded send ledger; only confirmation invokes the network.
use ctdozlite_auth::outgoing::{Ledger, Phase, PhotoSnapshot};
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
fn ledger() -> &'static Mutex<Ledger> {
    static LEDGER: OnceLock<Mutex<Ledger>> = OnceLock::new();
    LEDGER.get_or_init(|| Mutex::new(Ledger::default()))
}
fn error(message: &str) -> Value {
    json!({"phase":"error","message":message})
}

pub fn prepare(account: &str, target: &str, group: bool, text: &str) -> Value {
    let Some((generation, _, session)) = crate::auth::snapshot() else {
        return json!({"phase":"requires_login"});
    };
    if session.login.as_ref().map(|login| login.uin.as_str()) != Some(account) {
        return error("Tài khoản đã thay đổi. Hãy mở lại hội thoại.");
    }
    let Ok(mut ledger) = ledger().lock() else {
        return error("Không mở được danh sách lượt gửi.");
    };
    if !crate::auth::is_session(generation) {
        return error("Phiên đã thay đổi trước khi chuẩn bị gửi.");
    }
    ledger.clear_other_accounts(generation);
    match ledger.prepare(generation,account,target,group,text) {
        Ok(id)=>json!({"phase":"prepared","ticket":id.to_string()}),
        Err(_)=>error("Không tạo được lượt gửi. Kiểm tra nội dung, người nhận và trạng thái lượt trước; tin chưa rõ kết quả sẽ không được tự gửi lại."),
    }
}
pub fn prepare_photo(
    account: &str,
    target: &str,
    group: bool,
    caption: &str,
    digest: &str,
    bytes: Vec<u8>,
) -> Value {
    let Some((generation, _, session)) = crate::auth::snapshot() else {
        return json!({"phase":"requires_login"});
    };
    if session.login.as_ref().map(|login| login.uin.as_str()) != Some(account) {
        return error("Tài khoản đã thay đổi. Hãy mở lại hội thoại.");
    }
    let photo = match PhotoSnapshot::from_gif(digest, bytes) {
        Ok(photo) => photo,
        Err(_) => return error("GIF bị thay đổi, không đúng định dạng hoặc vượt giới hạn."),
    };
    let metadata = json!({"photo_hash":photo.digest(),"width":photo.width(),"height":photo.height(),"bytes":photo.original_len()});
    let Ok(mut ledger) = ledger().lock() else {
        return error("Không mở được danh sách lượt gửi.");
    };
    if !crate::auth::is_session(generation) {
        return error("Phiên đã thay đổi trước khi chuẩn bị GIF.");
    }
    ledger.clear_other_accounts(generation);
    match ledger.prepare_photo(generation,account,target,group,caption,photo) {
        Ok(id)=>{let mut value=metadata;value["phase"]=json!("prepared");value["kind"]=json!("gif");value["ticket"]=json!(id.to_string());value},
        Err(_)=>error("Không tạo được lượt gửi GIF. Kiểm tra hạn mức bộ nhớ, người nhận và lượt gửi trước; kết quả chưa rõ sẽ không tự gửi lại."),
    }
}
fn receipt(entry: &ctdozlite_auth::outgoing::Intent) -> Value {
    json!({"phase":entry.phase.name(),"ticket":entry.id.to_string(),"text":entry.text,"kind":if entry.photo.is_some(){"gif"}else{"text"},"photo_hash":entry.photo.as_ref().map(PhotoSnapshot::digest)})
}
pub fn cancel(id: u64) {
    if let Ok(mut ledger) = ledger().lock() {
        ledger.cancel_preview(id);
    }
}
pub fn status(account: &str, target: &str, group: bool) -> Value {
    let Some((generation, _, session)) = crate::auth::snapshot() else {
        return json!({"phase":"requires_login"});
    };
    if session.login.as_ref().map(|login| login.uin.as_str()) != Some(account) {
        return error("Tài khoản đã thay đổi.");
    }
    let Ok(ledger) = ledger().lock() else {
        return error("Không đọc được trạng thái gửi.");
    };
    ledger
        .latest(generation, target, group)
        .map(receipt)
        .unwrap_or_else(|| json!({"phase":"none"}))
}
pub fn confirm(id: u64) -> Value {
    let Some((generation, _, session)) = crate::auth::snapshot() else {
        return json!({"phase":"requires_login"});
    };
    let intent = {
        let Ok(mut ledger) = ledger().lock() else {
            return error("Không mở được lượt gửi.");
        };
        match ledger.begin(id, generation) {
            Ok(intent) => intent,
            Err(_) => {
                ledger.cancel_preview(id);
                return error("Lượt gửi đã dùng, hết hạn, đang bận hoặc thuộc phiên khác.");
            }
        }
    };
    let phase = if !crate::auth::is_session(generation)
        || session.login.as_ref().map(|login| login.uin.as_str()) != Some(intent.account.as_str())
    {
        Phase::Rejected
    } else {
        match tokio::runtime::Runtime::new() {
            Ok(runtime) => runtime.block_on(async {
                let send = async {
                    if let Some(photo) = &intent.photo {
                        let file_name = format!("{}.gif", photo.digest());
                        let input = ctdozlite_auth::photo_transport::PhotoInput {
                            bytes: photo.bytes(),
                            file_name: &file_name,
                            mime: "image/gif",
                            caption: &intent.text,
                            width: photo.width(),
                            height: photo.height(),
                            original: true,
                        };
                        ctdozlite_auth::photo_transport::send_photo_if_current(
                            &session,
                            &intent.target,
                            intent.group,
                            &input,
                            intent.id,
                            ctdozlite_auth::photo_transport::PhotoPolicy::Companion,
                            || crate::auth::is_session(generation),
                        )
                        .await
                        .map(|receipt| receipt.response)
                    } else {
                        ctdozlite_auth::text_transport::send_text(
                            &session,
                            &intent.target,
                            intent.group,
                            &intent.text,
                            None,
                            intent.id,
                        )
                        .await
                    }
                };
                match tokio::time::timeout(
                    std::time::Duration::from_secs(if intent.photo.is_some() { 60 } else { 30 }),
                    send,
                )
                .await
                {
                    Ok(Ok(response)) => ctdozlite_auth::outgoing::response_phase(&response),
                    Ok(Err(error))
                        if error
                            .downcast_ref::<ctdozlite_auth::session::SessionError>()
                            .is_some_and(|e| {
                                matches!(e.code, 600 | -102 | 114 | 18022 | 18060 | 429)
                            }) =>
                    {
                        Phase::Rejected
                    }
                    _ => Phase::Unknown,
                }
            }),
            Err(_) => Phase::Rejected,
        }
    };
    if let Ok(mut ledger) = ledger().lock() {
        ledger.finish(id, phase);
    }
    let mut result = receipt(&intent);
    result["phase"] = json!(phase.name());
    result
}
