//! Portable PIN verification and resource-bounded local lock records.
//! Platform adapters own protected persistence, scheduling, UI and notification gating.
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Fixed Argon2id work factors; records cannot request attacker-chosen allocation/work.
pub const MEMORY_KIB: u32 = 19 * 1024;
/// Fixed passes over the memory matrix.
pub const ITERATIONS: u32 = 2;
/// Maximum persistent retry delay. This is an app-local throttle, not an OS security boundary.
pub const MAX_RETRY_SECONDS: u64 = 300;

/// Static, secret-free failure classifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidPin,
    InvalidRecord,
    Entropy,
    Derivation,
}

/// Validate a 6–12 digit ASCII PIN without Unicode confusables or surrounding whitespace.
pub fn valid_pin(pin: &str) -> bool {
    (6..=12).contains(&pin.len()) && pin.bytes().all(|byte| byte.is_ascii_digit())
}
/// Compare confirmation without ordinary string equality or accepting malformed PINs.
pub fn matching_pins(first: &str, second: &str) -> bool {
    valid_pin(first) && bool::from(first.as_bytes().ct_eq(second.as_bytes()))
}

/// Salted verifier; deliberately has no Debug implementation.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verifier {
    version: u8,
    salt: [u8; 16],
    digest: [u8; 32],
}
fn derive(pin: &str, salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let params = Params::new(MEMORY_KIB, ITERATIONS, 1, Some(32)).map_err(|_| Error::Derivation)?;
    let mut digest = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(pin.as_bytes(), salt, &mut *digest)
        .map_err(|_| Error::Derivation)?;
    Ok(digest)
}
impl Verifier {
    /// Create an independently salted verifier. Never persist the raw PIN.
    /// # Errors
    /// Rejects malformed PINs, entropy failures and derivation failures.
    pub fn create(pin: &str) -> Result<Self, Error> {
        if !valid_pin(pin) {
            return Err(Error::InvalidPin);
        }
        Self::create_validated(pin)
    }

    /// Create a verifier for the four-digit hidden-conversation PIN.
    pub fn create_hidden_chat(pin: &str) -> Result<Self, Error> {
        if pin.len() != 4 || !pin.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::InvalidPin);
        }
        Self::create_validated(pin)
    }

    fn create_validated(pin: &str) -> Result<Self, Error> {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|_| Error::Entropy)?;
        Ok(Self {
            version: 1,
            salt,
            digest: *derive(pin, &salt)?,
        })
    }
    /// Verify using fixed work factors and a constant-time digest comparison.
    /// # Errors
    /// Rejects an unsupported record, invalid PIN syntax or failed KDF.
    pub fn verify(&self, pin: &str) -> Result<bool, Error> {
        if !valid_pin(pin) {
            return Err(Error::InvalidPin);
        }
        self.verify_validated(pin)
    }

    /// Verify the hidden-conversation PIN without changing the app-lock rules.
    pub fn verify_hidden_chat(&self, pin: &str) -> Result<bool, Error> {
        if pin.len() != 4 || !pin.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::InvalidPin);
        }
        self.verify_validated(pin)
    }

    fn verify_validated(&self, pin: &str) -> Result<bool, Error> {
        if self.version != 1 {
            return Err(Error::InvalidRecord);
        }
        Ok(bool::from(self.digest.ct_eq(&*derive(pin, &self.salt)?)))
    }
    /// Validate the supported storage version without running the KDF.
    pub fn valid(&self) -> bool {
        self.version == 1
    }
    /// Compare loaded verifier identities without exposing early digest differences.
    pub fn same(&self, other: &Self) -> bool {
        self.version == other.version
            && bool::from(self.salt.ct_eq(&other.salt) & self.digest.ct_eq(&other.digest))
    }
}

/// UI lock behavior stored with its verifier, never in an unrelated settings checkbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Idle timeout in seconds; validated to 60–3600.
    pub idle_seconds: u64,
    /// Lock immediately when the app loses focus or is hidden.
    pub lock_on_blur: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            idle_seconds: 300,
            lock_on_blur: true,
        }
    }
}
impl Policy {
    /// Reject invalid timeouts rather than silently disabling automatic locking.
    pub fn valid(&self) -> bool {
        (60..=3600).contains(&self.idle_seconds)
    }
    /// Evaluate timeout before activity so the first event after a long suspension cannot bypass it.
    pub fn should_lock(&self, idle_seconds: u64, focused: bool) -> bool {
        idle_seconds >= self.idle_seconds || (self.lock_on_blur && !focused)
    }
}

/// Versioned lock configuration and persistent retry state. No plaintext PIN is present.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// Format version.
    pub version: u8,
    /// Revision increments on every successful mutation.
    pub revision: u64,
    /// None is a persisted, explicitly disabled lock.
    pub verifier: Option<Verifier>,
    /// Validated automatic-lock choices.
    pub policy: Policy,
    /// Consecutive failed verifications, capped before persistence.
    pub failures: u8,
    /// UTC retry deadline; platform adapters also enforce an in-process monotonic deadline.
    pub retry_until: u64,
}
impl Record {
    /// A fresh, unconfigured lock. Loading malformed existing data must never use this fallback.
    pub fn fresh() -> Self {
        Self {
            version: 1,
            revision: 0,
            verifier: None,
            policy: Policy::default(),
            failures: 0,
            retry_until: 0,
        }
    }
    /// Validate all non-secret metadata before any verifier/KDF operation.
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.policy.valid()
            && self.failures <= 16
            && !matches!(&self.verifier, Some(verifier) if !verifier.valid())
            && (self.verifier.is_some() || (self.failures == 0 && self.retry_until == 0))
    }
    /// Compare an expected record for stale/external changes before writing.
    pub fn same(&self, other: &Self) -> bool {
        self.version == other.version
            && self.revision == other.revision
            && self.policy == other.policy
            && self.failures == other.failures
            && self.retry_until == other.retry_until
            && match (&self.verifier, &other.verifier) {
                (None, None) => true,
                (Some(a), Some(b)) => a.same(b),
                _ => false,
            }
    }
    /// Record one rejected verification; platform storage must commit this before allowing another attempt.
    pub fn failed(&mut self, now: u64) -> u64 {
        self.failures = self.failures.saturating_add(1).min(16);
        let wait = (1u64 << (self.failures - 1).min(9)).min(MAX_RETRY_SECONDS);
        self.retry_until = now.saturating_add(wait);
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn argon2id_matches_rfc9106_section_5_3_known_answer() {
        let params = argon2::ParamsBuilder::new()
            .m_cost(32)
            .t_cost(3)
            .p_cost(4)
            .data(argon2::AssociatedData::new(&[4; 12]).unwrap())
            .build()
            .unwrap();
        let argon =
            Argon2::new_with_secret(&[3; 8], Algorithm::Argon2id, Version::V0x13, params).unwrap();
        let mut tag = [0u8; 32];
        argon
            .hash_password_into(&[1; 32], &[2; 16], &mut tag)
            .unwrap();
        assert_eq!(
            tag,
            [
                0x0d, 0x64, 0x0d, 0xf5, 0x8d, 0x78, 0x76, 0x6c, 0x08, 0xc0, 0x37, 0xa3, 0x4a, 0x8b,
                0x53, 0xc9, 0xd0, 0x1e, 0xf0, 0x45, 0x2d, 0x75, 0xb6, 0x5e, 0xb5, 0x25, 0x20, 0xe9,
                0x6b, 0x01, 0xe6, 0x59
            ]
        );
    }
    #[test]
    fn pin_syntax_rejects_whitespace_unicode_controls_and_length_boundaries() {
        for bad in [
            "",
            "12345",
            "1234567890123",
            " 246810",
            "246810\n",
            "٢٤٦٨١٠",
            "１２３４５６",
            "12\0abc",
        ] {
            assert!(!valid_pin(bad));
        }
        assert!(valid_pin("246810"));
        assert!(valid_pin("123456789012"));
    }
    #[test]
    fn independently_salted_verifiers_roundtrip_without_serializing_pin() {
        let first = Verifier::create("246810").unwrap();
        let other = Verifier::create("246810").unwrap();
        assert!(!first.same(&other));
        assert!(first.verify("246810").unwrap());
        assert!(!first.verify("246811").unwrap());
        let serialized = serde_json::to_string(&first).unwrap();
        assert!(!serialized.contains("246810"));
        let restored: Verifier = serde_json::from_str(&serialized).unwrap();
        assert!(restored.same(&first));
        assert!(restored.verify("246810").unwrap());
    }
    #[test]
    fn invalid_record_versions_and_malicious_metadata_are_rejected_before_kdf() {
        let mut record = Record::fresh();
        record.policy.idle_seconds = 0;
        assert!(!record.valid());
        record.policy = Policy::default();
        record.failures = 1;
        assert!(!record.valid());
        record.failures = 0;
        record.version = 2;
        assert!(!record.valid());
        let mut verifier = Verifier {
            version: 2,
            salt: [0; 16],
            digest: [0; 32],
        };
        assert_eq!(verifier.verify("246810"), Err(Error::InvalidRecord));
        verifier.version = 1;
        assert_eq!(verifier.verify("bad"), Err(Error::InvalidPin));
        assert!(
            serde_json::from_str::<Verifier>(r#"{"version":1,"salt":[],"digest":[]}"#).is_err()
        );
    }
    #[test]
    fn failures_escalate_and_saturate_without_deadline_overflow() {
        let mut record = Record::fresh();
        assert_eq!(record.failed(100), 1);
        assert_eq!(record.failed(101), 2);
        for _ in 0..1000 {
            assert!(record.failed(u64::MAX - 1) <= 300);
            assert_eq!(record.retry_until, u64::MAX);
        }
        assert_eq!(record.failures, 16);
    }
    #[test]
    fn elapsed_idle_timeout_is_evaluated_before_new_activity_and_blur_is_optional() {
        let mut policy = Policy::default();
        assert!(!policy.should_lock(299, true));
        assert!(policy.should_lock(300, true));
        assert!(policy.should_lock(0, false));
        policy.lock_on_blur = false;
        assert!(!policy.should_lock(0, false));
        assert!(policy.should_lock(301, true));
    }
}
