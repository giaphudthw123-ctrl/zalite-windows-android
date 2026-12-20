//! Offline native preview and optional realtime burst using synthetic data only.
use std::time::{Duration, Instant};
struct Preview {
    app: zalo_rust::gui::ZaloGuiApp,
    started: Instant,
    checkpoint: usize,
    burst: bool,
    workload: bool,
    frames: usize,
}
impl eframe::App for Preview {
    fn update(&mut self, ctx: &eframe::egui::Context, frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if std::env::args().any(|a| a == "--atlas") {
            zalo_rust::gui::render_preview_icon_atlas(ctx);
            return;
        }
        if self.burst && self.started.elapsed() >= Duration::from_secs(5) {
            if self.workload {
                self.app.preview_catch_up(ctx);
                println!("preview-catch-up delivered=1148 overlap=200 unique_with_seed=1000");
            } else {
                self.app.preview_burst(ctx, 1000);
                println!("preview-burst injected=1000");
            }
            self.burst = false;
        }
        eframe::App::update(&mut self.app, ctx, frame);
        self.frames += 1;
        let checkpoints = [2, 5, 7, 15, 30];
        if let Some(seconds) = checkpoints.get(self.checkpoint) {
            let due = Duration::from_secs(*seconds);
            if self.started.elapsed() >= due {
                let (count, height) = self.app.preview_metrics();
                println!(
                    "preview-metrics elapsed_ms={} messages={} composer_pt={:.1} frames={} timeline_limit={}",
                    self.started.elapsed().as_millis(),
                    count,
                    height,
                    self.frames,
                    self.app.preview_timeline_limit(),
                );
                self.frames = 0;
                self.checkpoint += 1;
            }
            if let Some(next) = checkpoints.get(self.checkpoint) {
                ctx.request_repaint_after(
                    Duration::from_secs(*next).saturating_sub(self.started.elapsed()),
                );
            }
        }
        if self.burst {
            ctx.request_repaint_after(
                Duration::from_secs(5).saturating_sub(self.started.elapsed()),
            );
        }
    }
}
fn main() -> anyhow::Result<()> {
    let workload = std::env::args().any(|a| a == "--workload");
    let data = std::env::temp_dir().join(if workload {
        "zalite-offline-workload-preview"
    } else {
        "zalite-offline-compact-preview"
    });
    std::fs::create_dir_all(&data)?;
    std::env::set_current_dir(data)?;
    let burst = workload || std::env::args().any(|a| a == "--burst");
    let options = eframe::NativeOptions {
        persist_window: false,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(if std::env::args().any(|a|a=="--tiny") { [640.0,540.0] } else if std::env::args().any(|a|a=="--small") { [800.0,600.0] } else { [1280.0,800.0] })
            .with_decorations(false)
            .with_title("Zalite — Offline preview"),
        ..Default::default()
    };
    eframe::run_native(
        "Zalite offline",
        options,
        Box::new(move |cc| {
            let app = zalo_rust::gui::offline_compact_preview(cc)?;
            Ok(Box::new(Preview {
                app,
                started: Instant::now(),
                checkpoint: 0,
                burst,
                workload,
                frames: 0,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Preview: {e}"))
}
