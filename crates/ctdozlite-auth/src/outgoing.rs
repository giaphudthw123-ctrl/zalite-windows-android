//! Bounded, memory-only send intents. An uncertain POST is never automatically retried.
use anyhow::{ensure, Result};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Immutable GIF bytes verified outside the ledger lock; terminal receipts keep only metadata.
#[derive(Clone)]
pub struct PhotoSnapshot {
    bytes: Arc<[u8]>,
    digest: String,
    width: u32,
    height: u32,
    original_len: usize,
}
impl PhotoSnapshot {
    /// Bind a bounded GIF snapshot to the library content identity supplied by the caller.
    ///
    /// # Errors
    /// Rejects invalid size, GIF structure/animation budgets or a mismatching SHA-256 identity.
    /// Callers must also run their full decoder before allowing confirmation.
    pub fn from_gif(expected: &str, bytes: Vec<u8>) -> Result<Self> {
        use sha2::{Digest, Sha256};
        ensure!(
            !bytes.is_empty() && bytes.len() as u64 <= ctdozlite_core::MAX_GIF_BYTES,
            "invalid GIF size"
        );
        let dimensions = ctdozlite_core::gif_animation_info(&bytes)
            .ok_or_else(|| anyhow::anyhow!("invalid GIF structure or animation budget"))?
            .dimensions;
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        ensure!(digest == expected, "GIF identity changed");
        let original_len = bytes.len();
        Ok(Self {
            bytes: bytes.into(),
            digest,
            width: dimensions.width,
            height: dimensions.height,
            original_len,
        })
    }
    /// Snapshot bytes; never a path reopened after confirmation.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// Content fingerprint retained even after receipt bytes are released.
    pub fn digest(&self) -> &str {
        &self.digest
    }
    /// Width validated by the portable GIF rules.
    pub fn width(&self) -> u32 {
        self.width
    }
    /// Height validated by the portable GIF rules.
    pub fn height(&self) -> u32 {
        self.height
    }
    /// Original compressed size, retained in terminal metadata after bytes are released.
    pub fn original_len(&self) -> usize {
        self.original_len
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Prepared,
    InFlight,
    Accepted,
    Rejected,
    Unknown,
}
impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::InFlight => "sending",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Unknown => "unknown",
        }
    }
}
#[derive(Clone)]
pub struct Intent {
    pub id: u64,
    pub generation: u64,
    pub account: String,
    pub target: String,
    pub group: bool,
    pub text: String,
    pub phase: Phase,
    pub photo: Option<PhotoSnapshot>,
    created: std::time::Instant,
}
#[derive(Default)]
pub struct Ledger {
    entries: BTreeMap<u64, Intent>,
}

fn canonical_target(target: &str, group: bool) -> &str {
    if group {
        target
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
    } else {
        target
    }
}

impl Ledger {
    pub fn prepare(
        &mut self,
        generation: u64,
        account: &str,
        target: &str,
        group: bool,
        text: &str,
    ) -> Result<u64> {
        self.prepare_payload(generation, account, target, group, text, None)
    }
    /// Prepare a single-use image intent sharing the same capacity and in-flight gate as text.
    ///
    /// # Errors
    /// Rejects invalid recipients/captions, equivalent pending/uncertain intents, expired snapshots
    /// or more than 16 MiB of retained image bytes. The caption may be empty.
    pub fn prepare_photo(
        &mut self,
        generation: u64,
        account: &str,
        target: &str,
        group: bool,
        caption: &str,
        photo: PhotoSnapshot,
    ) -> Result<u64> {
        self.prepare_payload(generation, account, target, group, caption, Some(photo))
    }
    fn prepare_payload(
        &mut self,
        generation: u64,
        account: &str,
        target: &str,
        group: bool,
        text: &str,
        photo: Option<PhotoSnapshot>,
    ) -> Result<u64> {
        self.entries.retain(|_, entry| {
            entry.phase != Phase::Prepared
                || entry.created.elapsed() < std::time::Duration::from_secs(120)
        });
        let target = canonical_target(target, group);
        for id in [account, target] {
            ensure!(
                !id.is_empty() && id.len() <= 64 && id.bytes().all(|c| c.is_ascii_digit()),
                "invalid account or recipient"
            );
        }
        ensure!(
            (photo.is_some() || !text.trim().is_empty()) && text.encode_utf16().count() <= 4000,
            "invalid text length"
        );
        if let Some(photo) = &photo {
            ensure!(!photo.bytes.is_empty(), "released photo snapshot");
            let retained: usize = self
                .entries
                .values()
                .filter_map(|entry| entry.photo.as_ref())
                .map(|photo| photo.bytes.len())
                .sum();
            ensure!(
                retained + photo.bytes.len() <= 16 * 1024 * 1024,
                "photo outbox byte capacity reached"
            );
        }
        ensure!(
            !text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
            "invalid text controls"
        );
        ensure!(
            !self
                .entries
                .values()
                .any(|entry| entry.generation == generation
                    && entry.account == account
                    && entry.target == target
                    && entry.group == group
                    && entry.text == text
                    && entry.photo.as_ref().map(PhotoSnapshot::digest)
                        == photo.as_ref().map(PhotoSnapshot::digest)
                    && matches!(
                        entry.phase,
                        Phase::Prepared | Phase::InFlight | Phase::Unknown
                    )),
            "equivalent intent pending or uncertain"
        );
        if self.entries.len() >= 32 {
            if let Some(id) = self
                .entries
                .iter()
                .find(|(_, entry)| matches!(entry.phase, Phase::Accepted | Phase::Rejected))
                .map(|(id, _)| *id)
            {
                self.entries.remove(&id);
            }
        }
        ensure!(self.entries.len() < 32, "outbox capacity reached");
        let id = crate::text_transport::next_client_message_id();
        self.entries.insert(
            id,
            Intent {
                id,
                generation,
                account: account.into(),
                target: target.into(),
                group,
                text: text.into(),
                phase: Phase::Prepared,
                photo,
                created: std::time::Instant::now(),
            },
        );
        Ok(id)
    }
    pub fn begin(&mut self, id: u64, generation: u64) -> Result<Intent> {
        ensure!(
            !self
                .entries
                .values()
                .any(|entry| entry.phase == Phase::InFlight),
            "send already in progress"
        );
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("unknown intent"))?;
        ensure!(entry.generation == generation, "account changed");
        ensure!(entry.phase == Phase::Prepared, "intent already consumed");
        ensure!(
            entry.created.elapsed() < std::time::Duration::from_secs(120),
            "preview expired"
        );
        entry.phase = Phase::InFlight;
        Ok(entry.clone())
    }
    pub fn finish(&mut self, id: u64, phase: Phase) {
        if let Some(entry) = self.entries.get_mut(&id) {
            if entry.phase == Phase::InFlight
                && matches!(phase, Phase::Accepted | Phase::Rejected | Phase::Unknown)
            {
                entry.phase = phase;
                if let Some(photo) = entry.photo.as_mut() {
                    photo.bytes = Arc::from([]);
                }
            }
        }
    }
    pub fn cancel_preview(&mut self, id: u64) {
        if self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.phase == Phase::Prepared)
        {
            self.entries.remove(&id);
        }
    }
    pub fn get(&self, id: u64, generation: u64) -> Option<&Intent> {
        self.entries
            .get(&id)
            .filter(|entry| entry.generation == generation)
    }
    pub fn latest(&self, generation: u64, target: &str, group: bool) -> Option<&Intent> {
        let target = canonical_target(target, group);
        self.entries.values().rev().find(|entry| {
            entry.generation == generation && entry.target == target && entry.group == group
        })
    }
    pub fn clear_other_accounts(&mut self, generation: u64) {
        self.entries
            .retain(|_, entry| entry.generation == generation || entry.phase == Phase::InFlight);
    }
}

pub fn response_phase(response: &serde_json::Value) -> Phase {
    match response
        .get("error_code")
        .and_then(serde_json::Value::as_i64)
    {
        Some(0) => {
            let identity = [
                response,
                response.get("data").unwrap_or(&serde_json::Value::Null),
            ]
            .iter()
            .any(|value| {
                ["msgId", "globalMsgId", "messageId", "msg_id"]
                    .iter()
                    .any(|key| match value.get(*key) {
                        Some(serde_json::Value::String(id)) => {
                            !id.is_empty()
                                && id != "0"
                                && id.len() <= 128
                                && !id.chars().any(|c| c.is_whitespace() || c.is_control())
                        }
                        Some(serde_json::Value::Number(id)) => id.as_u64().is_some_and(|n| n > 0),
                        _ => false,
                    })
            });
            if identity {
                Phase::Accepted
            } else {
                Phase::Unknown
            }
        }
        Some(_) => Phase::Rejected,
        None => Phase::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn photo(bytes: Vec<u8>) -> PhotoSnapshot {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        PhotoSnapshot::from_gif(&digest, bytes).unwrap()
    }
    fn sample() -> PhotoSnapshot {
        photo(include_bytes!("../../../docs/verification/sample-animated-48x48.gif").to_vec())
    }
    #[test]
    fn image_snapshot_requires_matching_identity_size_and_dimensions() {
        let bytes = include_bytes!("../../../docs/verification/sample-animated-48x48.gif").to_vec();
        assert!(PhotoSnapshot::from_gif(&"0".repeat(64), bytes).is_err());
        for bytes in [
            Vec::new(),
            vec![0; 10],
            vec![0; 8 * 1024 * 1024 + 1],
            b"GIF89a\xff\xff\xff\xff".to_vec(),
        ] {
            assert!(PhotoSnapshot::from_gif(&"0".repeat(64), bytes).is_err());
        }
        let photo = sample();
        assert_eq!((photo.width(), photo.height()), (48, 48));
        assert_eq!(photo.bytes().len(), 3551);
    }
    #[test]
    fn photo_and_text_share_single_flight_but_not_payload_identity() {
        let mut ledger = Ledger::default();
        let image = ledger
            .prepare_photo(1, "100", "group_200", true, "hello", sample())
            .unwrap();
        let text = ledger
            .prepare(1, "100", "group_200", true, "hello")
            .unwrap();
        let snapshot = ledger.begin(image, 1).unwrap();
        assert!(ledger.begin(text, 1).is_err());
        ledger.finish(image, Phase::Unknown);
        assert_eq!(snapshot.photo.as_ref().unwrap().bytes().len(), 3551);
        assert!(ledger
            .get(image, 1)
            .unwrap()
            .photo
            .as_ref()
            .unwrap()
            .bytes()
            .is_empty());
        assert!(ledger
            .prepare_photo(1, "100", "group_200", true, "hello", sample())
            .is_err());
        assert!(ledger.begin(text, 1).is_ok());
    }
    #[test]
    fn photo_budget_is_released_by_terminal_result_and_cancel() {
        let mut ledger = Ledger::default();
        let mut bytes = sample().bytes().to_vec();
        bytes.pop();
        bytes.extend([0x21, 0xfe]);
        while bytes.len() + 258 < 8 * 1024 * 1024 {
            bytes.push(255);
            bytes.extend([0; 255]);
        }
        let remaining = 8 * 1024 * 1024 - bytes.len() - 3;
        assert!((1..=255).contains(&remaining));
        bytes.push(remaining as u8);
        bytes.extend(vec![0; remaining]);
        bytes.extend([0, 0x3b]);
        assert_eq!(bytes.len(), 8 * 1024 * 1024);
        let first = ledger
            .prepare_photo(1, "100", "200", false, "", photo(bytes.clone()))
            .unwrap();
        bytes[3553] = 1;
        let second = ledger
            .prepare_photo(1, "100", "201", false, "", photo(bytes))
            .unwrap();
        assert!(ledger
            .prepare_photo(1, "100", "202", false, "", sample())
            .is_err());
        ledger.begin(first, 1).unwrap();
        ledger.finish(first, Phase::Rejected);
        assert!(ledger
            .prepare_photo(1, "100", "202", false, "", sample())
            .is_ok());
        ledger.cancel_preview(second);
        assert!(ledger.get(second, 1).is_none());
    }
    #[test]
    fn empty_photo_caption_is_valid_but_controls_and_stale_confirmation_are_not() {
        let mut ledger = Ledger::default();
        assert!(ledger
            .prepare_photo(1, "100", "200", false, "bad\0caption", sample())
            .is_err());
        let id = ledger
            .prepare_photo(1, "100", "200", false, "", sample())
            .unwrap();
        assert!(ledger.begin(id, 2).is_err());
        ledger.entries.get_mut(&id).unwrap().created =
            std::time::Instant::now() - std::time::Duration::from_secs(121);
        assert!(ledger.begin(id, 1).is_err());
        let next = ledger
            .prepare_photo(1, "100", "200", false, "", sample())
            .unwrap();
        assert_ne!(next, id);
        assert!(ledger.get(id, 1).is_none());
    }
    #[test]
    fn validates_unicode_limits_controls_and_recipient_boundaries() {
        let mut ledger = Ledger::default();
        for target in ["", "peer", "1/2", "1?token=x", "١٢٣"] {
            assert!(ledger.prepare(1, "100", target, false, "hello").is_err());
        }
        for text in [" ", "a\0b", "a\u{1b}b"] {
            assert!(ledger.prepare(1, "100", "200", false, text).is_err());
        }
        assert!(ledger
            .prepare(1, "100", "200", false, &"😀".repeat(2001))
            .is_err());
        assert!(ledger
            .prepare(1, "100", "200", false, &"😀".repeat(2000))
            .is_ok());
        assert!(ledger
            .prepare(1, "100", "group_300", true, "Xin chào\nDòng hai")
            .is_ok());
        assert_eq!(ledger.latest(1, "group_300", true).unwrap().target, "300");
        assert!(ledger.latest(2, "group_300", true).is_none());
    }
    #[test]
    fn confirmation_is_single_use_and_preserves_exact_text_and_client_id() {
        let mut ledger = Ledger::default();
        let id = ledger
            .prepare(1, "100", "200", false, "**literal**\nXin chào")
            .unwrap();
        let intent = ledger.begin(id, 1).unwrap();
        assert_eq!(intent.id, id);
        assert_eq!(intent.text, "**literal**\nXin chào");
        assert!(ledger.begin(id, 1).is_err());
        ledger.finish(id, Phase::Accepted);
        assert!(ledger.begin(id, 1).is_err());
    }
    #[test]
    fn account_change_and_expired_preview_never_start_send() {
        let mut ledger = Ledger::default();
        let id = ledger.prepare(1, "100", "200", false, "hello").unwrap();
        assert!(ledger.begin(id, 2).is_err());
        assert!(ledger.get(id, 2).is_none());
        ledger.entries.get_mut(&id).unwrap().created =
            std::time::Instant::now() - std::time::Duration::from_secs(121);
        assert!(ledger.begin(id, 1).is_err());
    }
    #[test]
    fn uncertain_result_blocks_duplicate_without_retry() {
        let mut ledger = Ledger::default();
        let id = ledger.prepare(1, "100", "200", false, "hello").unwrap();
        ledger.begin(id, 1).unwrap();
        ledger.finish(id, Phase::Unknown);
        assert!(ledger.begin(id, 1).is_err());
        assert!(ledger.prepare(1, "100", "200", false, "hello").is_err());
        assert!(ledger.prepare(1, "100", "201", false, "hello").is_ok());
    }
    #[test]
    fn no_parallel_send_and_cancel_only_removes_unsent_preview() {
        let mut ledger = Ledger::default();
        let a = ledger.prepare(1, "100", "200", false, "one").unwrap();
        let b = ledger.prepare(1, "100", "200", false, "two").unwrap();
        ledger.begin(a, 1).unwrap();
        assert!(ledger.begin(b, 1).is_err());
        ledger.cancel_preview(a);
        assert!(ledger.get(a, 1).is_some());
        ledger.cancel_preview(b);
        assert!(ledger.get(b, 1).is_none());
    }
    #[test]
    fn capacity_is_bounded_and_unknown_receipts_are_not_silently_retried() {
        let mut ledger = Ledger::default();
        for i in 0..32 {
            let id = ledger
                .prepare(1, "100", "200", false, &i.to_string())
                .unwrap();
            ledger.begin(id, 1).unwrap();
            ledger.finish(id, Phase::Unknown);
        }
        assert!(ledger.prepare(1, "100", "200", false, "new").is_err());
        ledger.clear_other_accounts(2);
        assert!(ledger.prepare(2, "300", "200", false, "new").is_ok());
    }
    #[test]
    fn keepalive_or_missing_identity_is_not_an_acknowledgement() {
        use serde_json::json;
        assert_eq!(response_phase(&json!({"error_code":0})), Phase::Unknown);
        assert_eq!(
            response_phase(&json!({"error_code":0,"data":null})),
            Phase::Unknown
        );
        assert_eq!(
            response_phase(&json!({"error_code":0,"data":{"msgId":"server-1"}})),
            Phase::Accepted
        );
        for id in [json!(null), json!(0), json!("0"), json!(""), json!("a\nb")] {
            assert_eq!(
                response_phase(&json!({"error_code":0,"data":{"msgId":id}})),
                Phase::Unknown
            );
        }
        assert_eq!(response_phase(&json!({"error_code":600})), Phase::Rejected);
        for value in [json!({}), json!({"error_code":"0"}), json!(null)] {
            assert_eq!(response_phase(&value), Phase::Unknown);
        }
    }
}
