# ADR 0021: Backport sleeping eframe event-loop control flow

- **Status:** Accepted for prototype verification
- **Date:** 2026-11-29

## Evidence

During the GIF import milestone an isolated, unauthenticated Windows executable retained approximately 96–97% of one CPU core. Its hot thread instruction samples resolved principally to winit new-events/message dispatch and Instant timing. A fresh launch without Computer Use measured only 0.156%, and a second-launch restore case measured 10.69%; the issue is state-dependent, so these are separate workloads, not interchangeable baselines.

The exact registry eframe0.29.1 check_redraw_requests sets ControlFlow::Poll while consuming a timed repaint and only sets WaitUntil if another deadline remains. Poll may persist with an empty schedule. [Upstream issue8326](https://github.com/emilk/egui/issues/8326) and the [official implementation](https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs) describe the same mechanism and select a sleeping control flow explicitly. This is stronger evidence than guessing that GIF decoding or network polling caused the sampled UI loop.

## Decision

Keep eframe0.29.1 and all app dependency versions. Vendor the existing registry package source/data/normalized manifest/README with the official tag's MIT and Apache licenses, recording its original checksum and patch scope in LOCAL_PATCH.md. The only production source edit removes Poll in check_redraw_requests and always selects WaitUntil for a future deadline, otherwise Wait. request_redraw remains responsible for waking the loop. Do not throttle by sleeping in App::update, suppress background worker events or alter Zalo/Session behavior.

Cargo.lock switches only eframe's source to the repository path. This makes the fix reviewable/reproducible without editing a machine's Cargo cache. The standalone vendor regression has its own lockfile because Cargo does not run dependency unit tests from the application package. Its winit/egui/egui-winit/glutin versions match the app's; other standalone test dependency versions may differ and do not replace the app graph.

The Windows-only regression creates a real winit event loop with no app windows and a NoWindow WinitApp adapter. It invokes the actual wrapper method after inherited Poll, verifies an empty schedule sleeps, verifies a future deadline remains scheduled, then consumes a missing window's due request and verifies Poll is not retained. It does not send OS input, open Zalo, access accounts or depend on timing/CPU thresholds for its assertions.

## Verification boundary and rollback

Require this regression, existing Windows tests/build and repeated controlled runtime samples. A short CLI idle sample cannot prove that the original interactive high-CPU state is fixed on every system. No Computer Use input is resumed after the user's Esc stop; physical mouse/window interactions remain an explicit manual gate. New eframe DummyStorage dead-code warning becomes visible because local dependencies are linted; do not hide it or call whole-repo lint clean.

This is not a complete upgrade/backport of every hidden-window or rendering fix. Tray restore, minimize/maximize, capture protection, real-account rendering and other desktop platforms still require their appropriate tests. Rollback removes the Cargo patch and vendor source after reverting the lock entry; it restores the known upstream behavior and may reintroduce CPU spin. Prefer removing the local patch only after a compatible upstream upgrade includes the correction. Runtime results and exact artifacts belong in the [verification record](../verification/2026-11-29-gif-animation-budget.md).
