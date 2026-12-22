//! Opt-in aggregate persistence diagnostics. No event log, chat keys or message bodies.
use crate::chat::Thread;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

macro_rules! metrics {
    ($($key:ident),+ $(,)?) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Metric { $($key),+ }
        const NAMES: &[&str] = &[$(stringify!($key)),+];
        static VALUES: [AtomicU64; NAMES.len()] = [$( { let _ = stringify!($key); AtomicU64::new(0) } ),+];
    }
}

metrics! {
    PushBatches, PollBusy, PollRuns, PollRequests, PollBatches, HydratedBatches, PageBatches,
    LiveBatches, AckEvents, MergeUs, InputRows, FullBuilds, DeltaBuilds, BuildUs,
    DbRowsBuilt, CacheRowsBuilt, PendingWrites, PendingDbRows, PendingCacheRows,
    PeakWrites, PeakCacheRows, Dequeued, QueueUs, MaxQueueUs, Dropped, WrongOwner, CacheDiscarded,
    DbOk, DbErr, DbUs, WorkerCacheBuilds, WorkerCacheRows, Staged, Replaced, Flushes,
    CachePollOk, CachePollErr, CacheSyncOk, CacheSyncErr, CacheV2Ok, CacheV2Err,
    CacheOtherOk, CacheOtherErr, CacheDeferredOk, CacheDeferredErr, CacheSkipOwner,
    CacheSkipRevision, CacheAccountFiles, CacheAccountBytes, CacheSharedFiles, CacheSharedBytes,
    PhoneHydrate500Added, SyncHydrate500Added, V2Hydrate50Added,
    WindowState, ActiveRows, OtherRows, LocalPageRows, ImageLoads, PhotoRetries, Decoding, DecodedBytes,
    LiveInsertedRows, LiveIncomingRows, LiveReplayRows, LiveChangedRows, LiveMetadataOnly,
    HistoryInsertedRows, HistoryReplayRows, HistoryChangedRows, IgnoredRows,
    SyncDbInserted, QueuedDbInserted, PollMorePages, PollDrained, PollErrors,
    CatchUpWorkerDone, CatchUpWorkerErr, CatchUpCancelled, CatchUpUiDone,
    CatchUpNoWrite, CatchUpSqlOk, CatchUpSqlErr, CatchUpDropped, CatchUpPending,
    CatchUpWorkerMs, CatchUpUiMs, CatchUpSqlMs,
    PollDelivered, PollApplied, PollNoWrite, PollSqlOk, PollSqlErr, PollDropped, PollPending,
    PollWorkerMs, PollUiMs, PollSqlMs, PollMaxUiUs, PollMaxSqlUs,
}
use Metric::*;

static ENABLED: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! { static TESTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

pub(crate) fn enabled() -> bool {
    #[cfg(test)]
    return TESTING.with(|v| v.get());
    #[cfg(not(test))]
    ENABLED.load(Relaxed)
}

pub(crate) fn start() {
    if cfg!(test) || std::env::var_os("ZALITE_RUSH_PROBE").as_deref() != Some(std::ffi::OsStr::new("1"))
        || ENABLED.swap(true, Relaxed)
    {
        return;
    }
    if std::thread::Builder::new().name("rush-counters".into()).spawn(|| {
        let _ = record();
        ENABLED.store(false, Relaxed);
    }).is_err() {
        ENABLED.store(false, Relaxed);
    }
}

fn millis() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn record() -> std::io::Result<()> {
    use std::io::Write;
    use std::time::Duration;
    let path = format!("zalite-rush-{}-{}.csv", std::process::id(), millis());
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(path)?;
    writeln!(file, "unix_ms,{}", NAMES.join(","))?;
    let mut row = Vec::with_capacity(2048);
    // One bounded diagnostic session. All counters are cumulative except gauges.
    for _ in 0..3600 {
        row.clear();
        write!(row, "{}", millis())?;
        for value in &VALUES {
            write!(row, ",{}", value.load(Relaxed))?;
        }
        row.push(b'\n');
        file.write_all(&row)?;
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

pub(crate) fn add(key: Metric, value: u64) {
    if enabled() {
        VALUES[key as usize].fetch_add(value, Relaxed);
    }
}

pub(crate) fn rows(threads: &[Thread]) -> u64 {
    threads.iter().map(|t| t.messages.len() as u64).sum()
}

pub(crate) fn window_state(tray: bool, minimized: bool) {
    let state = if tray { 3 } else if minimized { 2 } else { 1 };
    VALUES[WindowState as usize].store(state, Relaxed);
}

pub(crate) fn history(threads: &[Thread], selected: usize) {
    if enabled() {
        let active = threads.get(selected).map_or(0, |t| t.messages.len() as u64);
        VALUES[ActiveRows as usize].store(active, Relaxed);
        VALUES[OtherRows as usize].store(rows(threads) - active, Relaxed);
    }
}

pub(crate) fn timer() -> Option<Instant> {
    enabled().then(Instant::now)
}

pub(crate) fn elapsed(key: Metric, start: Option<Instant>) {
    if let Some(start) = start {
        add(key, start.elapsed().as_micros() as u64);
    }
}

pub(crate) struct Gauge(Metric, u64);

pub(crate) fn gauge(key: Metric, value: u64) -> Option<Gauge> {
    enabled().then(|| {
        VALUES[key as usize].fetch_add(value, Relaxed);
        Gauge(key, value)
    })
}

impl Drop for Gauge {
    fn drop(&mut self) {
        VALUES[self.0 as usize].fetch_sub(self.1, Relaxed);
    }
}

/// Track explicit refreshes and periodic polling separately across the frame's actual write.
/// The marker follows the existing payload, so live traffic cannot delay the
/// reported completion by keeping unrelated persistence commands outstanding.
#[derive(Default)]
pub struct CatchUp(u64, u64, Option<Instant>);

impl CatchUp {
    pub(crate) fn worker_done(success: bool, cancelled: bool) -> Self {
        if !enabled() {
            return Self::default();
        }
        if cancelled || !success {
            add(if cancelled { CatchUpCancelled } else { CatchUpWorkerErr }, 1);
            return Self::default();
        }
        add(CatchUpWorkerDone, 1);
        add(CatchUpPending, 1);
        VALUES[CatchUpWorkerMs as usize].store(millis(), Relaxed);
        Self(1, 0, None)
    }

    pub(crate) fn polled() -> Self {
        if !enabled() { return Self::default(); }
        add(PollDelivered, 1);
        add(PollPending, 1);
        VALUES[PollWorkerMs as usize].store(millis(), Relaxed);
        Self(0, 1, Some(Instant::now()))
    }

    pub(crate) fn absorb(&mut self, mut other: Self) {
        self.0 += std::mem::take(&mut other.0);
        self.1 += std::mem::take(&mut other.1);
        if let Some(at) = other.2.take() {
            self.2 = Some(self.2.map_or(at, |existing| existing.min(at)));
        }
    }

    fn poll_stage(&self, stamp: Metric, peak: Metric) {
        if let Some(start) = self.2 {
            VALUES[stamp as usize].store(millis(), Relaxed);
            VALUES[peak as usize].fetch_max(start.elapsed().as_micros() as u64, Relaxed);
        }
    }

    pub(crate) fn applied(mut self, pending: &mut Self, needs_write: bool) {
        if self.0 == 0 && self.1 == 0 { return; }
        if self.0 > 0 {
            add(CatchUpUiDone, self.0);
            VALUES[CatchUpUiMs as usize].store(millis(), Relaxed);
        }
        if self.1 > 0 {
            add(PollApplied, self.1);
            self.poll_stage(PollUiMs, PollMaxUiUs);
        }
        if needs_write {
            pending.absorb(self);
        } else {
            self.finish(CatchUpNoWrite);
        }
    }

    pub(crate) fn committed(mut self, success: bool) {
        if self.0 == 0 && self.1 == 0 { return; }
        if success {
            self.poll_stage(PollSqlMs, PollMaxSqlUs);
            if self.0 > 0 {
                VALUES[CatchUpSqlMs as usize].store(millis(), Relaxed);
            }
        }
        self.finish(if success { CatchUpSqlOk } else { CatchUpSqlErr });
    }

    fn finish(&mut self, outcome: Metric) {
        let polls = std::mem::take(&mut self.1);
        if polls > 0 {
            add(match outcome {
                CatchUpNoWrite => PollNoWrite,
                CatchUpSqlOk => PollSqlOk,
                CatchUpSqlErr => PollSqlErr,
                _ => PollDropped,
            }, polls);
            VALUES[PollPending as usize].fetch_sub(polls, Relaxed);
        }
        let count = std::mem::take(&mut self.0);
        if count > 0 {
            add(outcome, count);
            VALUES[CatchUpPending as usize].fetch_sub(count, Relaxed);
        }
    }
}

impl Drop for CatchUp {
    fn drop(&mut self) {
        // Covers stale accounts, replaced sessions and closed channels.
        self.finish(CatchUpDropped);
    }
}

/// Own the pending counts until the receiver takes the command or either end drops it.
pub struct PendingWrite {
    pub(crate) catch_up: CatchUp,
    at: Instant,
    db: u64,
    cache: u64,
    received: bool,
}

impl PendingWrite {
    pub(crate) fn queued(start: Option<Instant>, db: &[Thread], cache: Option<&[Thread]>) -> Option<Self> {
        let start = start?;
        let at = Instant::now();
        let built = at.duration_since(start).as_micros() as u64;
        add(BuildUs, built);
        add(if cache.is_some() { DeltaBuilds } else { FullBuilds }, 1);
        let db = rows(db);
        let cache = cache.map_or(0, rows);
        add(DbRowsBuilt, db);
        add(CacheRowsBuilt, cache);
        add(PendingDbRows, db);
        let pending = VALUES[PendingWrites as usize].fetch_add(1, Relaxed) + 1;
        let cached = VALUES[PendingCacheRows as usize].fetch_add(cache, Relaxed) + cache;
        VALUES[PeakWrites as usize].fetch_max(pending, Relaxed);
        VALUES[PeakCacheRows as usize].fetch_max(cached, Relaxed);
        Some(Self { at, db, cache, received: false, catch_up: CatchUp::default() })
    }

    pub(crate) fn receive(mut self) -> CatchUp {
        self.received = true;
        let us = self.at.elapsed().as_micros() as u64;
        add(Dequeued, 1);
        add(QueueUs, us);
        VALUES[MaxQueueUs as usize].fetch_max(us, Relaxed);
        std::mem::take(&mut self.catch_up)
    }
}

impl Drop for PendingWrite {
    fn drop(&mut self) {
        VALUES[PendingWrites as usize].fetch_sub(1, Relaxed);
        VALUES[PendingDbRows as usize].fetch_sub(self.db, Relaxed);
        VALUES[PendingCacheRows as usize].fetch_sub(self.cache, Relaxed);
        if !self.received {
            add(Dropped, 1);
        }
    }
}

#[cfg(test)]
pub(crate) fn value(key: Metric) -> u64 {
    VALUES[key as usize].load(Relaxed)
}

#[cfg(test)]
pub(crate) fn enable_test() {
    TESTING.with(|v| v.set(true));
}
