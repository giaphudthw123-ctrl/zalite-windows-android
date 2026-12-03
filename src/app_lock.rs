//! Local screen-lock actor. This protects visible UI, not the chat database or process memory.
use ctdozlite_security::{Policy, Record, Verifier};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender, TrySendError},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

static BLOCK_NOTIFICATIONS: AtomicBool = AtomicBool::new(cfg!(target_os = "windows"));
/// Suppress app notifications while the Windows lock is loading, locked or unavailable.
pub fn notifications_blocked() -> bool {
    BLOCK_NOTIFICATIONS.load(Ordering::Acquire)
}
/// Publish only a UI-accepted lock decision, never an unscoped background unlock result.
pub(crate) fn block_notifications(blocked: bool) {
    BLOCK_NOTIFICATIONS.store(blocked, Ordering::Release);
}

/// Refuse non-GUI Session access when this data directory has a configured or unreadable PIN.
/// # Errors
/// Requires the Windows GUI for a configured lock; corrupt data remains fail-closed.
pub fn require_non_gui_allowed(path: &Path) -> anyhow::Result<()> {
    if let Some(record) = Engine::read(&path.join("app-lock.bin"))? {
        anyhow::ensure!(record.verifier.is_none(),"Đã bật khóa PIN. Hãy mở giao diện Windows để xác thực; chế độ dòng lệnh chưa hỗ trợ PIN.");
    }
    Ok(())
}

/// Visible, secret-free lock states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    Disabled,
    Locked,
    Unlocked,
    Fault,
}
/// A worker result contains no PIN or verifier.
#[derive(Clone, Debug)]
pub struct View {
    /// Current lock state.
    pub phase: Phase,
    /// Configured idle/focus behavior.
    pub policy: Policy,
    /// Relative retry delay for UI display; the actor is the enforcing authority.
    pub retry_seconds: u64,
    /// Static, non-sensitive status text.
    pub message: &'static str,
}
impl View {
    fn new(phase: Phase, policy: Policy, message: &'static str) -> Self {
        Self {
            phase,
            policy,
            retry_seconds: 0,
            message,
        }
    }
    /// True until a validated load/verification explicitly permits rendering private content.
    pub fn blocked(&self) -> bool {
        !matches!(self.phase, Phase::Disabled | Phase::Unlocked)
    }
}

/// Worker commands own their secret inputs and wipe them when consumed or dropped.
pub enum Action {
    /// Retry protected loading without an empty-data fallback on corrupt files.
    Reload,
    /// Hide content without modifying stored credentials.
    Lock,
    /// Verify the current PIN, subject to persistent and monotonic throttling.
    Unlock(Zeroizing<String>),
    /// Set or change PIN and policy; changing an existing PIN requires the current PIN.
    Configure {
        current: Zeroizing<String>,
        new: Zeroizing<String>,
        policy: Policy,
    },
    /// Disable only after verifying the existing PIN and persisting a disabled record.
    Disable(Zeroizing<String>),
}
struct Request {
    id: u64,
    action: Action,
}
/// Scoped worker completion, preventing a late unlock from undoing a newer lock.
pub struct Event {
    /// Request sequence.
    pub id: u64,
    /// Non-sensitive result.
    pub view: View,
}

/// Bounded actor endpoint. Disk and password derivation never run on the UI thread.
pub struct Client {
    tx: SyncSender<Request>,
    rx: Receiver<Event>,
}
impl Client {
    #[cfg(test)]
    pub(crate) fn for_test(root: PathBuf) -> Self {
        Self::spawn(Some(root), || {})
    }
    /// Start the Windows adapter in its current data directory. No existing file is rewritten at startup.
    pub fn start(wake: eframe::egui::Context) -> Self {
        Self::spawn(None, move || wake.request_repaint())
    }
    fn spawn(root: Option<PathBuf>, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, requests) = mpsc::sync_channel::<Request>(4);
        let (events, rx) = mpsc::channel();
        // Dropping the closure on spawn failure disconnects both channels.
        let _ = std::thread::Builder::new()
            .name("app-lock".into())
            .spawn(move || {
                let path = root
                    .or_else(|| std::env::current_dir().ok())
                    .map(|root| root.join("app-lock.bin"));
                let mut engine = Engine::new(path);
                while let Ok(request) = requests.recv() {
                    let view = engine.run(request.action);
                    if events
                        .send(Event {
                            id: request.id,
                            view,
                        })
                        .is_err()
                    {
                        break;
                    }
                    wake();
                }
            });
        Self { tx, rx }
    }
    /// Queue without blocking; rejected commands immediately drop/wipe secret inputs.
    pub fn send(&self, id: u64, action: Action) -> bool {
        match self.tx.try_send(Request { id, action }) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }
    /// Drain a completed operation without blocking the frame.
    pub fn try_recv(&self) -> Result<Event, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "zalite-lock-fixture-{}-{nonce}",
                std::process::id()
            ));
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn path(&self) -> PathBuf {
            self.0.join("app-lock.bin")
        }
        fn engine(&self) -> Engine {
            Engine::new(Some(self.path()))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if let (Ok(root), Ok(base)) =
                (self.0.canonicalize(), std::env::temp_dir().canonicalize())
            {
                if root.parent() == Some(base.as_path())
                    && root
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .starts_with("zalite-lock-fixture-")
                {
                    // Best-effort cleanup is limited to this canonical, private fixture directory.
                    let _ = std::fs::remove_dir_all(&root);
                }
            }
        }
    }
    fn pin(value: &str) -> Zeroizing<String> {
        Zeroizing::new(value.into())
    }
    fn configure(current: &str, new: &str) -> Action {
        Action::Configure {
            current: pin(current),
            new: pin(new),
            policy: Policy::default(),
        }
    }
    #[test]
    fn setup_unlock_change_restart_disable_use_the_actual_protected_store() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        assert_eq!(engine.run(Action::Reload).phase, Phase::Disabled);
        assert_eq!(engine.run(configure("", "246810")).phase, Phase::Locked);
        assert!(require_non_gui_allowed(&fixture.0).is_err());
        let bytes = std::fs::read(fixture.path()).unwrap();
        assert!(!bytes.windows(6).any(|window| window == b"246810"));
        assert!(serde_json::from_slice::<Record>(&bytes).is_err());
        assert!(crate::session_storage::read_protected_bounded(&fixture.path(), 8192).is_ok());
        assert_eq!(
            engine.run(Action::Unlock(pin("246810"))).phase,
            Phase::Unlocked
        );
        assert_eq!(
            engine.run(configure("246810", "753951")).phase,
            Phase::Locked
        );
        let revision = engine.record.as_ref().unwrap().revision;
        drop(engine);
        let mut restarted = fixture.engine();
        assert_eq!(restarted.run(Action::Reload).phase, Phase::Locked);
        assert_eq!(restarted.record.as_ref().unwrap().revision, revision);
        assert!(!restarted
            .record
            .as_ref()
            .unwrap()
            .verifier
            .as_ref()
            .unwrap()
            .verify("246810")
            .unwrap());
        assert_eq!(
            restarted.run(Action::Unlock(pin("753951"))).phase,
            Phase::Unlocked
        );
        assert_eq!(
            restarted.run(Action::Disable(pin("753951"))).phase,
            Phase::Disabled
        );
        drop(restarted);
        let mut disabled = fixture.engine();
        assert_eq!(disabled.run(Action::Reload).phase, Phase::Disabled);
    }
    #[test]
    fn failed_pin_retry_survives_restart_and_does_not_run_more_attempts_while_waiting() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        engine.run(Action::Reload);
        engine.run(configure("", "246810"));
        let mut history = engine.record.clone().unwrap();
        history.failures = 7;
        engine.persist(history).unwrap();
        let failed = engine.run(Action::Unlock(pin("246811")));
        assert_eq!(failed.phase, Phase::Locked);
        assert!(failed.retry_seconds > 100);
        let revision = engine.record.as_ref().unwrap().revision;
        drop(engine);
        let mut restarted = fixture.engine();
        let view = restarted.run(Action::Reload);
        assert_eq!(view.phase, Phase::Locked);
        assert!(view.retry_seconds > 100);
        assert_eq!(
            restarted.run(Action::Unlock(pin("246810"))).phase,
            Phase::Locked
        );
        assert_eq!(restarted.record.as_ref().unwrap().revision, revision);
    }
    #[test]
    fn corrupt_ciphertext_is_preserved_and_cannot_be_reset_by_reload_or_configure() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        engine.run(Action::Reload);
        engine.run(configure("", "246810"));
        drop(engine);
        let mut bytes = std::fs::read(fixture.path()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(fixture.path(), &bytes).unwrap();
        let mut failed = fixture.engine();
        assert_eq!(failed.run(Action::Reload).phase, Phase::Fault);
        assert_eq!(failed.run(configure("", "753951")).phase, Phase::Fault);
        assert_eq!(std::fs::read(fixture.path()).unwrap(), bytes);
        std::fs::remove_file(fixture.path()).unwrap();
        assert_eq!(failed.run(Action::Reload).phase, Phase::Fault);
    }
    #[test]
    fn plaintext_oversize_and_uninitialized_commands_never_open_the_gate() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        assert_eq!(engine.run(Action::Lock).phase, Phase::Fault);
        drop(engine);
        for bytes in [serde_json::to_vec(&Record::fresh()).unwrap(), vec![0; 8193]] {
            std::fs::write(fixture.path(), &bytes).unwrap();
            let mut failed = fixture.engine();
            assert_eq!(failed.run(Action::Reload).phase, Phase::Fault);
            assert_eq!(std::fs::read(fixture.path()).unwrap(), bytes);
            drop(failed);
        }
    }
    #[test]
    fn a_live_guard_handle_excludes_another_writer_but_a_leftover_file_does_not() {
        let fixture = Fixture::new();
        let mut first = fixture.engine();
        assert_eq!(first.run(Action::Reload).phase, Phase::Disabled);
        let mut second = fixture.engine();
        assert_eq!(second.run(Action::Reload).phase, Phase::Fault);
        drop(first);
        assert_eq!(second.run(Action::Reload).phase, Phase::Disabled);
    }
    #[test]
    fn external_valid_record_changes_are_not_silently_overwritten() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        engine.run(Action::Reload);
        engine.run(configure("", "246810"));
        let mut external = engine.record.clone().unwrap();
        external.revision += 1;
        external.policy.idle_seconds = 900;
        crate::session_storage::write(&fixture.path(), &serde_json::to_vec(&external).unwrap())
            .unwrap();
        let bytes = std::fs::read(fixture.path()).unwrap();
        assert_eq!(
            engine.run(Action::Unlock(pin("246810"))).phase,
            Phase::Fault
        );
        assert_eq!(std::fs::read(fixture.path()).unwrap(), bytes);
    }
    #[test]
    fn invalid_pin_policy_never_enables_a_lock_and_actor_events_remain_scoped() {
        let fixture = Fixture::new();
        let mut engine = fixture.engine();
        engine.run(Action::Reload);
        assert_eq!(engine.run(configure("", "bad")).phase, Phase::Disabled);
        assert!(!fixture.path().exists());
        drop(engine);
        let client = Client::for_test(fixture.0.clone());
        assert!(client.send(42, Action::Reload));
        let deadline = Instant::now() + Duration::from_secs(10);
        let event = loop {
            if let Ok(event) = client.try_recv() {
                break event;
            }
            assert!(Instant::now() < deadline, "Worker never completed");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(event.id, 42);
        assert_eq!(event.view.phase, Phase::Disabled);
        drop(client);
    }
}

struct Engine {
    path: Option<PathBuf>,
    record: Option<Record>,
    existed: bool,
    unlocked: bool,
    fault: bool,
    retry_at: Option<Instant>,
    guard: Option<std::fs::File>,
}
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}
impl Engine {
    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            record: None,
            existed: false,
            unlocked: false,
            fault: false,
            retry_at: None,
            guard: None,
        }
    }
    fn acquire_guard(&mut self) -> anyhow::Result<()> {
        if self.guard.is_some() {
            return Ok(());
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let guard_path = self
                .path
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No lock directory"))?
                .with_extension("guard");
            if let Ok(metadata) = guard_path.symlink_metadata() {
                anyhow::ensure!(metadata.is_file(), "Unsafe guard path");
            }
            // The live exclusive handle, not the existence of a leftover file, owns the writer.
            // Drop releases it after queued worker operations finish; no UI mutex or KDF lock.
            self.guard = Some(
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .share_mode(0)
                    .open(guard_path)?,
            );
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        anyhow::bail!("Protected lock adapter unavailable")
    }
    fn read(path: &Path) -> anyhow::Result<Option<Record>> {
        match path.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Ok(metadata) => anyhow::ensure!(
                metadata.is_file() && metadata.len() <= 8192,
                "Invalid lock file"
            ),
            Err(error) => return Err(error.into()),
        }
        let bytes = Zeroizing::new(crate::session_storage::read_protected_bounded(path, 8192)?);
        anyhow::ensure!(bytes.len() <= 4096, "Invalid cleartext lock size");
        let record: Record = serde_json::from_slice(&bytes)?;
        anyhow::ensure!(record.valid(), "Invalid lock record");
        Ok(Some(record))
    }
    fn snapshot(&self, message: &'static str) -> View {
        let policy = self
            .record
            .as_ref()
            .map(|record| record.policy)
            .unwrap_or_default();
        if self.fault {
            return View::new(Phase::Fault,policy,"Không đọc hoặc lưu được kho PIN. Nội dung vẫn khóa; dữ liệu gốc được giữ. Hãy khôi phục tệp hoặc thử đọc lại.");
        }
        let phase = if self
            .record
            .as_ref()
            .and_then(|r| r.verifier.as_ref())
            .is_none()
        {
            Phase::Disabled
        } else if self.unlocked {
            Phase::Unlocked
        } else {
            Phase::Locked
        };
        let mut view = View::new(phase, policy, message);
        view.retry_seconds = self
            .retry_at
            .map(|deadline| {
                deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .saturating_add(1)
            })
            .unwrap_or(0);
        if self
            .retry_at
            .is_some_and(|deadline| deadline <= Instant::now())
        {
            view.retry_seconds = 0;
        }
        view
    }
    fn persist(&mut self, mut next: Record) -> anyhow::Result<()> {
        anyhow::ensure!(self.guard.is_some(), "Lock writer unavailable");
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("No lock directory"))?;
        let current = Self::read(path)?;
        match (&self.record, &current) {
            (Some(expected), Some(current)) => {
                anyhow::ensure!(expected.same(current), "Lock changed externally")
            }
            (Some(expected), None) => anyhow::ensure!(
                !self.existed && expected.revision == 0,
                "Lock file disappeared"
            ),
            _ => anyhow::bail!("Lock state unavailable"),
        }
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("Revision exhausted"))?;
        anyhow::ensure!(next.valid(), "Invalid lock transition");
        let bytes = Zeroizing::new(serde_json::to_vec(&next)?);
        crate::session_storage::write(path, &bytes)?;
        let verified = Self::read(path)?.ok_or_else(|| anyhow::anyhow!("Missing lock readback"))?;
        anyhow::ensure!(next.same(&verified), "Lock readback mismatch");
        self.record = Some(verified);
        self.existed = true;
        Ok(())
    }
    fn verify(&mut self, pin: &str) -> anyhow::Result<bool> {
        if self
            .retry_at
            .is_some_and(|deadline| deadline > Instant::now())
        {
            return Ok(false);
        }
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("No lock directory"))?;
        let current = Self::read(path)?.ok_or_else(|| anyhow::anyhow!("Missing lock record"))?;
        let record = self
            .record
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No record"))?;
        anyhow::ensure!(record.same(&current), "Lock changed externally");
        let verifier = record
            .verifier
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not configured"))?;
        let ok = match verifier.verify(pin) {
            Ok(ok) => ok,
            Err(ctdozlite_security::Error::InvalidPin) => false,
            Err(_) => anyhow::bail!("PIN verification unavailable"),
        };
        let mut next = record.clone();
        if ok {
            next.failures = 0;
            next.retry_until = 0;
        } else {
            let seconds = next.failed(unix_now());
            self.retry_at = Some(Instant::now() + Duration::from_secs(seconds));
        }
        self.persist(next)?;
        if ok {
            self.retry_at = None;
        }
        Ok(ok)
    }
    fn execute(&mut self, action: Action) -> anyhow::Result<&'static str> {
        match action {
            Action::Reload => {
                self.acquire_guard()?;
                let path = self
                    .path
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("No lock directory"))?;
                self.existed |= match path.symlink_metadata() {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                    _ => true,
                };
                let current = Self::read(path)?;
                anyhow::ensure!(current.is_some() || !self.existed, "Lock file disappeared");
                self.existed |= current.is_some();
                let record = current.unwrap_or_else(Record::fresh);
                let wait = record
                    .retry_until
                    .saturating_sub(unix_now())
                    .min(ctdozlite_security::MAX_RETRY_SECONDS);
                self.retry_at = (wait > 0).then(|| Instant::now() + Duration::from_secs(wait));
                self.record = Some(record);
                self.unlocked = false;
                self.fault = false;
                Ok("Đã đọc kho PIN.")
            }
            Action::Lock => {
                anyhow::ensure!(self.record.is_some() && !self.fault, "Lock unavailable");
                self.unlocked = false;
                Ok("Ứng dụng đã khóa.")
            }
            action => {
                anyhow::ensure!(!self.fault && self.record.is_some(), "Lock unavailable");
                match action {
                    Action::Unlock(pin) => {
                        self.unlocked = false;
                        if self.verify(&pin)? {
                            self.unlocked = true;
                            Ok("Đã mở khóa.")
                        } else {
                            Ok("PIN chưa đúng hoặc đang trong thời gian chờ. Bản nháp được giữ.")
                        }
                    }
                    Action::Configure {
                        current,
                        new,
                        policy,
                    } => {
                        if !policy.valid() || !ctdozlite_security::valid_pin(&new) {
                            return Ok("PIN cần 6–12 chữ số; thời gian tự khóa từ 1 đến 60 phút.");
                        }
                        if self
                            .record
                            .as_ref()
                            .and_then(|r| r.verifier.as_ref())
                            .is_some()
                            && !self.verify(&current)?
                        {
                            self.unlocked = false;
                            return Ok("PIN hiện tại chưa đúng hoặc đang phải chờ.");
                        }
                        let verifier = Verifier::create(&new)
                            .map_err(|_| anyhow::anyhow!("PIN creation failed"))?;
                        let mut next = self
                            .record
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No record"))?;
                        next.verifier = Some(verifier);
                        next.policy = policy;
                        next.failures = 0;
                        next.retry_until = 0;
                        self.persist(next)?;
                        self.unlocked = false;
                        self.retry_at = None;
                        Ok("Đã lưu PIN và khóa ứng dụng. Nhập PIN vừa đặt để tiếp tục.")
                    }
                    Action::Disable(pin) => {
                        if !self.verify(&pin)? {
                            self.unlocked = false;
                            return Ok("PIN hiện tại chưa đúng hoặc đang phải chờ.");
                        }
                        let mut next = self
                            .record
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("No record"))?;
                        next.verifier = None;
                        next.failures = 0;
                        next.retry_until = 0;
                        self.persist(next)?;
                        self.unlocked = false;
                        self.retry_at = None;
                        Ok("Đã tắt khóa PIN.")
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    fn run(&mut self, action: Action) -> View {
        match self.execute(action) {
            Ok(message) => self.snapshot(message),
            Err(_) => {
                self.fault = true;
                self.unlocked = false;
                self.snapshot("")
            }
        }
    }
}
