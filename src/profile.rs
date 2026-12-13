//! Editable self-profile snapshots and conservative, single-attempt updates.
//! Protocol evidence: `re-notes/2026-12-13-profile-update.md`.

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Datelike, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::time::{timeout, timeout_at, Duration, Instant};

use crate::session::Session;

const BUSINESS_UNKNOWN: &str =
    "Chưa xác minh được thông tin Business. Hãy tải lại hồ sơ trước khi lưu.";

/// User-editable fields; an empty birthday is never replaced with a fabricated date.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProfileDraft {
    pub name: String,
    pub birthday: String,
    pub gender: Option<u8>,
}

#[derive(Clone)]
enum BusinessPreservation {
    Unknown,
    VerifiedAbsent,
    Verified(Map<String, Value>),
}

/// Current self-profile values bound to their authenticated owner.
/// Business fields stay private so an editor cannot accidentally erase them.
#[derive(Clone)]
pub struct EditableSelfProfile {
    pub owner_uid: String,
    pub name: String,
    pub birthday: Option<NaiveDate>,
    pub gender: Option<u8>,
    business: BusinessPreservation,
}

impl EditableSelfProfile {
    /// Return why saving is disabled without concealing readable profile fields.
    pub fn save_block_reason(&self) -> Option<&'static str> {
        matches!(self.business, BusinessPreservation::Unknown).then_some(BUSINESS_UNKNOWN)
    }

    /// Create an editor draft using the familiar Vietnamese date format.
    pub fn draft(&self) -> ProfileDraft {
        ProfileDraft {
            name: self.name.clone(),
            birthday: self
                .birthday
                .map(|date| date.format("%d/%m/%Y").to_string())
                .unwrap_or_default(),
            gender: self.gender,
        }
    }
}

/// Validated profile data, separate from both the editor and preserved Business data.
#[derive(Clone)]
pub struct ValidatedProfileUpdate {
    name: String,
    birthday: NaiveDate,
    gender: u8,
}

/// Validate a nonblank Unicode name, actual calendar date and explicit gender.
///
/// # Errors
/// Returns a Vietnamese field error for missing or invalid input, including future dates.
/// Server-specific name rules remain the server's responsibility.
pub fn validate_profile_draft(
    draft: &ProfileDraft,
    today: NaiveDate,
) -> Result<ValidatedProfileUpdate, String> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("Tên hiển thị không được để trống.".into());
    }
    let birthday = parse_date(&draft.birthday)
        .ok_or_else(|| "Nhập ngày sinh hợp lệ theo DD/MM/YYYY hoặc YYYY-MM-DD.".to_string())?;
    if birthday > today {
        return Err("Ngày sinh không được nằm trong tương lai.".into());
    }
    let gender = draft
        .gender
        .filter(|value| *value <= 1)
        .ok_or_else(|| "Hãy chọn giới tính được Zalo hỗ trợ.".to_string())?;
    Ok(ValidatedProfileUpdate {
        name: name.into(),
        birthday,
        gender,
    })
}

fn parse_date(text: &str) -> Option<NaiveDate> {
    ["%d/%m/%Y", "%Y-%m-%d"]
        .iter()
        .find_map(|format| NaiveDate::parse_from_str(text.trim(), format).ok())
        .filter(|date| (1..=9999).contains(&date.year()))
}

#[derive(Deserialize)]
struct Envelope {
    error_code: i64,
    data: Value,
}

fn envelope(response: &Value) -> Result<Envelope> {
    let response: Envelope = serde_json::from_value(response.clone())
        .map_err(|_| anyhow!("Phản hồi hồ sơ không hợp lệ."))?;
    if response.error_code != 0 {
        bail!(
            "Máy chủ từ chối thao tác hồ sơ (mã {}).",
            response.error_code
        );
    }
    Ok(response)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelfProfileRecord {
    #[serde(default)]
    user_id: Option<Value>,
    #[serde(default)]
    uid: Option<Value>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    zalo_name: Option<String>,
    #[serde(default)]
    sdob: Option<String>,
    #[serde(default)]
    dob: Option<Value>,
    #[serde(default)]
    gender: Option<i64>,
}

#[derive(Deserialize)]
struct SelfProfileData {
    profile: SelfProfileRecord,
}

fn identity(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().into()),
        Value::Number(number) => number
            .as_u64()
            .filter(|id| *id > 0)
            .map(|id| id.to_string()),
        _ => None,
    }
}

/// Parse sanitized or decrypted API envelopes without performing I/O.
/// A missing or uncertain Business response preserves view access but disables saving.
///
/// # Errors
/// Returns an error if the self-profile response is malformed, rejected or for another owner.
pub fn parse_editable_self(
    owner_uid: &str,
    self_response: &Value,
    business_response: Option<&Value>,
) -> Result<EditableSelfProfile> {
    let data: SelfProfileData = serde_json::from_value(envelope(self_response)?.data)
        .map_err(|_| anyhow!("Không đọc được các trường hồ sơ cá nhân."))?;
    let profile = data.profile;
    let uid = profile
        .user_id
        .as_ref()
        .and_then(identity)
        .or_else(|| profile.uid.as_ref().and_then(identity))
        .ok_or_else(|| anyhow!("Hồ sơ không có mã tài khoản hợp lệ."))?;
    if owner_uid.is_empty() || uid != owner_uid {
        bail!("Hồ sơ không thuộc tài khoản đang chọn.");
    }
    let raw_date = profile.sdob.as_deref().unwrap_or_default();
    let birthday = parse_date(raw_date).filter(|date| {
        !(profile.dob.as_ref().and_then(Value::as_i64) == Some(0)
            && date.year() == 1970
            && date.month() == 1
            && date.day() == 1)
    });
    Ok(EditableSelfProfile {
        owner_uid: uid,
        name: profile
            .display_name
            .filter(|name| !name.trim().is_empty())
            .or(profile.zalo_name)
            .unwrap_or_default(),
        birthday,
        gender: profile
            .gender
            .filter(|value| (0..=1).contains(value))
            .map(|value| value as u8),
        business: business_response
            .map(parse_business)
            .unwrap_or(BusinessPreservation::Unknown),
    })
}

fn parse_business(response: &Value) -> BusinessPreservation {
    let Ok(response) = envelope(response) else {
        return BusinessPreservation::Unknown;
    };
    // pkgId confirms the documented response shape, not whether the account is personal.
    if response.data.get("pkgId").and_then(Value::as_u64).is_none() {
        return BusinessPreservation::Unknown;
    }
    match response.data.get("biz") {
        Some(Value::Null) => BusinessPreservation::VerifiedAbsent,
        Some(Value::Object(fields)) if fields.is_empty() => BusinessPreservation::VerifiedAbsent,
        Some(Value::Object(fields)) if fields.get("cate").and_then(Value::as_u64).is_some() => {
            BusinessPreservation::Verified(fields.clone())
        }
        _ => BusinessPreservation::Unknown,
    }
}

fn account_uid(session: &Session) -> Result<&str> {
    if !session
        .zpw_sek
        .as_deref()
        .is_some_and(|token| !token.is_empty())
    {
        bail!("Chưa đăng nhập tài khoản Zalo.");
    }
    session
        .login
        .as_ref()
        .map(|login| login.uin.as_str())
        .filter(|uid| !uid.is_empty())
        .ok_or_else(|| anyhow!("Chưa đăng nhập tài khoản Zalo."))
}

async fn fetch_self_response(session: &Session) -> Result<Value> {
    let params = session.encoded_params(&json!({"avatar_size": 240, "imei": session.imei}))?;
    let path = format!(
        "/api/social/profile/me-v2?{}&params={params}&os=8",
        session.common_params()
    );
    let response = session
        .get_endpoint("profile", &path)
        .await
        .context("Không tải được hồ sơ cá nhân.")?;
    Ok(session
        .maybe_decrypt(response, session.session_key_bytes())
        .await)
}

async fn fetch_business_response(session: &Session, uid: &str) -> Result<Value> {
    let params = session.encoded_params(&json!({"fid": uid}))?;
    let path = format!("/api/social/friend/get-bizacc?{}", session.common_params());
    let response = session
        .post_endpoint_form("profile", &path, format!("params={params}"))
        .await
        .context("Không xác minh được thông tin Business.")?;
    Ok(session
        .maybe_decrypt(response, session.session_key_bytes())
        .await)
}

/// Fetch editable self fields and verified Business preservation data within 25 seconds.
/// A Business timeout leaves the readable snapshot available with saving disabled.
///
/// # Errors
/// Returns an error for missing login, self-profile timeout, transport or invalid self response.
pub async fn fetch_editable_self(session: &Session) -> Result<EditableSelfProfile> {
    let owner = account_uid(session)?.to_string();
    let deadline = Instant::now() + Duration::from_secs(25);
    let me = timeout_at(deadline, fetch_self_response(session))
        .await
        .map_err(|_| anyhow!("Tải hồ sơ quá thời gian chờ. Hãy thử lại."))??;
    let mut profile = parse_editable_self(&owner, &me, None)?;
    if let Ok(Ok(business)) = timeout_at(deadline, fetch_business_response(session, &owner)).await {
        profile.business = parse_business(&business);
    }
    Ok(profile)
}

fn update_params(profile: &EditableSelfProfile, draft: &ValidatedProfileUpdate) -> Result<Value> {
    let business = match &profile.business {
        BusinessPreservation::Unknown => bail!(BUSINESS_UNKNOWN),
        BusinessPreservation::VerifiedAbsent => Value::Object(Map::new()),
        BusinessPreservation::Verified(fields) => Value::Object(fields.clone()),
    };
    Ok(json!({
        "profile": json!({"name":draft.name,"dob":draft.birthday.format("%Y-%m-%d").to_string(),"gender":draft.gender}).to_string(),
        "biz": business.to_string(),
        "language": "vi",
    }))
}

fn acknowledge_update(response: &Value) -> Result<()> {
    if envelope(response)?.data.is_null() {
        // Session's generic empty HTTP keepalive response is not a profile-update ACK.
        bail!("Máy chủ chưa xác nhận cập nhật hồ sơ. Hãy tải lại hồ sơ để kiểm tra.");
    }
    Ok(())
}

/// Save a same-owner profile once, preserving Business fields and awaiting a server ACK.
/// Does not mutate session/UI state or refetch; callers distinguish refresh failure after success.
///
/// # Errors
/// Returns an error before sending for invalid input, another owner or uncertain Business data.
/// A timeout or rejected/malformed ACK is returned without retrying the write.
pub async fn update_self(
    session: &Session,
    snapshot: &EditableSelfProfile,
    draft: &ProfileDraft,
) -> Result<()> {
    if account_uid(session)? != snapshot.owner_uid {
        bail!("Hồ sơ không thuộc tài khoản đang chọn.");
    }
    let today = (Utc::now() + chrono::Duration::hours(7)).date_naive();
    let validated = validate_profile_draft(draft, today).map_err(anyhow::Error::msg)?;
    let params = session.encoded_params(&update_params(snapshot, &validated)?)?;
    let url = format!(
        "{}/api/social/profile/update?{}",
        session.domains.profile.trim_end_matches('/'),
        session.common_params()
    );
    let response = timeout(
        Duration::from_secs(20),
        session.post_form(&url, format!("params={params}")),
    )
    .await
    .map_err(|_| anyhow!("Cập nhật hồ sơ quá thời gian chờ. Hãy tải lại để kiểm tra."))?
    .context("Không gửi được cập nhật hồ sơ. Hãy tải lại để kiểm tra trước khi thử lại.")?;
    acknowledge_update(
        &session
            .maybe_decrypt(response, session.session_key_bytes())
            .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 13).unwrap()
    }
    fn me() -> Value {
        json!({"error_code":0,"data":{"profile":{
            "userId":"self-1","displayName":"Người dùng thử","sdob":"15/08/2004","gender":1
        }}})
    }
    fn draft() -> ProfileDraft {
        ProfileDraft {
            name: "  Ánh 🌙  ".into(),
            birthday: "29/02/2004".into(),
            gender: Some(1),
        }
    }
    fn snapshot(business: &Value) -> EditableSelfProfile {
        parse_editable_self("self-1", &me(), Some(business)).unwrap()
    }

    #[test]
    fn profile_update_payload_preserves_business_and_nested_string_types() {
        let biz = json!({"error_code":0,"data":{"pkgId":42,"biz":{
            "cate":4,"desc":"Thông tin đang có","addr":"Địa chỉ thử","future":{"retained":true}
        }}});
        let profile = snapshot(&biz);
        let params = update_params(
            &profile,
            &validate_profile_draft(&draft(), today()).unwrap(),
        )
        .unwrap();
        assert_eq!(params["language"], "vi");
        let fields: Value = serde_json::from_str(params["profile"].as_str().unwrap()).unwrap();
        assert_eq!(
            fields,
            json!({"name":"Ánh 🌙","dob":"2004-02-29","gender":1})
        );
        let business: Value = serde_json::from_str(params["biz"].as_str().unwrap()).unwrap();
        assert_eq!(business, biz["data"]["biz"]);
    }

    #[test]
    fn uncertain_business_blocks_writing_without_losing_visible_profile() {
        for biz in [
            json!({"error_code":1,"data":{}}),
            json!({"error_code":0,"data":{"pkgId":0}}),
            json!({"error_code":0,"data":{"biz":null}}),
            json!({"error_code":0,"data":{"pkgId":1,"biz":{"desc":"Missing category"}}}),
        ] {
            let profile = snapshot(&biz);
            assert_eq!(profile.name, "Người dùng thử");
            assert!(profile.save_block_reason().is_some());
            assert!(update_params(
                &profile,
                &validate_profile_draft(&draft(), today()).unwrap()
            )
            .is_err());
        }
        let profile = parse_editable_self("self-1", &me(), None).unwrap();
        assert!(profile.save_block_reason().is_some());
    }

    #[test]
    fn explicit_absent_business_is_distinct_from_a_missing_snapshot() {
        for biz in [Value::Null, json!({})] {
            let profile = snapshot(&json!({"error_code":0,"data":{"pkgId":0,"biz":biz}}));
            assert_eq!(profile.save_block_reason(), None);
            assert!(update_params(
                &profile,
                &validate_profile_draft(&draft(), today()).unwrap()
            )
            .is_ok());
        }
    }

    #[test]
    fn profile_validation_never_fabricates_birthday_or_gender() {
        for date in ["", "29/02/2003", "31/04/2004", "2027-01-01"] {
            let mut data = draft();
            data.birthday = date.into();
            assert!(validate_profile_draft(&data, today()).is_err(), "{date}");
        }
        let mut data = draft();
        data.birthday = "2004-02-29".into();
        assert!(validate_profile_draft(&data, today()).is_ok());
        for gender in [None, Some(2)] {
            data.gender = gender;
            assert!(validate_profile_draft(&data, today()).is_err());
        }
        data = draft();
        data.name = "  ".into();
        assert!(validate_profile_draft(&data, today()).is_err());
    }

    #[test]
    fn profile_envelopes_and_owner_are_checked() {
        for response in [
            json!({}),
            json!({"error_code":"0","data":{}}),
            json!({"error_code":114,"data":{}}),
            json!({"error_code":0,"data":{}}),
        ] {
            assert!(parse_editable_self("self-1", &response, None).is_err());
        }
        assert!(parse_editable_self("other-owner", &me(), None).is_err());
        for response in [
            json!({}),
            json!({"error_code":114,"data":""}),
            json!({"error_code":0,"data":null}),
        ] {
            assert!(acknowledge_update(&response).is_err());
        }
        assert!(acknowledge_update(&json!({"error_code":0,"data":""})).is_ok());
    }

    #[test]
    fn unknown_birthday_stays_empty_in_the_editor() {
        let mut response = me();
        response["data"]["profile"]["sdob"] = json!("01/01/1970");
        response["data"]["profile"]["dob"] = json!(0);
        let profile = parse_editable_self("self-1", &response, None).unwrap();
        assert_eq!(profile.birthday, None);
        assert!(profile.draft().birthday.is_empty());
    }

    #[tokio::test]
    async fn profile_save_refuses_other_owner_and_unknown_business_before_network() {
        let mut session = Session::new(false, false, false).unwrap();
        session.login = Some(crate::session::LoginInfo {
            uin: "other-owner".into(),
            ..Default::default()
        });
        session.zpw_sek = Some("fixture-only-token".into());
        let profile = parse_editable_self("self-1", &me(), None).unwrap();
        assert!(update_self(&session, &profile, &draft())
            .await
            .unwrap_err()
            .to_string()
            .contains("tài khoản"));
        session.login.as_mut().unwrap().uin = "self-1".into();
        assert!(update_self(&session, &profile, &draft())
            .await
            .unwrap_err()
            .to_string()
            .contains("Business"));
    }
}
