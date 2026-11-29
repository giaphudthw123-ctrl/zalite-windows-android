# Local eframe 0.29.1 event-loop backport

Base: crates.io `eframe` 0.29.1, registry checksum
`8ac2645a9bf4826eb4e91488b1f17b8eaddeef09396706b2f14066461338e24f`.
Copied the normalized Cargo.toml, README, src/ and required data/ from the existing
Cargo registry package. LICENSE-MIT and LICENSE-APACHE are from upstream tag 0.29.1.
No cached registry source is modified.

Only production code change: `src/native/run.rs::check_redraw_requests` stops setting
ControlFlow::Poll and always selects WaitUntil(next deadline) or Wait when no timed
request remains. No event-loop sleeping is added to the UI update function, and the
deadline/request_redraw paths remain active. This narrowly backports the fix explained
in [egui #8326](https://github.com/emilk/egui/issues/8326) and the
[current upstream run.rs](https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs).
It does not backport newer eframe APIs, renderers, viewport logic or every hidden-window fix.

Local evidence: the isolated, logged-out Windows executable consumed about 97% of
one core. Sampling its hot thread resolved mainly to winit dispatch/new-events and
std::time::Instant calls, rather than GIF decoding or Zalo requests. See
`docs/verification/2026-11-29-gif-animation-budget.md` for before/after measurements
and verification boundaries. Remove this patch after a tested compatible eframe
upgrade includes the fix; updating Cargo.lock alone must not silently bypass it.

`run_idle_tests.rs` and its cfg(test, windows) module hook are local regression code,
not production behavior. Run:

```
cargo test --locked --manifest-path vendor/eframe/Cargo.toml --no-default-features --features default_fonts,glow --lib exhausted_repaint_queue_sleeps_and_preserves_future_deadlines
```

This standalone test uses its own lockfile; the application keeps its root lockfile.
The harness creates no app window and injects no user input. See ADR0021 for the
actual state transitions asserted and why this does not prove every UI lifecycle case.
