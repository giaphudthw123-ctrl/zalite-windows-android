//! Local regression: exercise the actual wrapper with a real event loop and no app window.
use super::*;
use std::sync::Arc;
use winit::{
    event::{DeviceEvent, DeviceId, WindowEvent},
    platform::{run_on_demand::EventLoopExtRunOnDemand, windows::EventLoopBuilderExtWindows},
    window::Window,
};

struct NoWindow;
impl WinitApp for NoWindow {
    fn egui_ctx(&self) -> Option<&egui::Context> {
        None
    }
    fn window(&self, _: WindowId) -> Option<Arc<Window>> {
        None
    }
    fn window_id_from_viewport_id(&self, _: egui::ViewportId) -> Option<WindowId> {
        None
    }
    fn save_and_destroy(&mut self) {}
    fn run_ui_and_paint(&mut self, _: &ActiveEventLoop, _: WindowId) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
    fn suspended(&mut self, _: &ActiveEventLoop) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
    fn resumed(&mut self, _: &ActiveEventLoop) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        _: DeviceId,
        _: DeviceEvent,
    ) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
    fn window_event(
        &mut self,
        _: &ActiveEventLoop,
        _: WindowId,
        _: WindowEvent,
    ) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
    #[cfg(feature = "accesskit")]
    fn on_accesskit_event(&mut self, _: accesskit_winit::Event) -> crate::Result<EventResult> {
        Ok(EventResult::Wait)
    }
}

#[derive(Default)]
struct Harness {
    checked: bool,
}
impl ApplicationHandler<UserEvent> for Harness {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let mut wrapper = WinitAppWrapper::new(NoWindow, true);
        event_loop.set_control_flow(ControlFlow::Poll);
        wrapper.check_redraw_requests(event_loop);
        assert_eq!(
            event_loop.control_flow(),
            ControlFlow::Wait,
            "empty repaint queue must clear an inherited Poll"
        );

        let id = WindowId::dummy();
        let later = Instant::now() + std::time::Duration::from_secs(60);
        wrapper.windows_next_repaint_times.insert(id, later);
        wrapper.check_redraw_requests(event_loop);
        assert_eq!(
            event_loop.control_flow(),
            ControlFlow::WaitUntil(later),
            "future deadline must remain scheduled"
        );

        wrapper
            .windows_next_repaint_times
            .insert(id, Instant::now());
        wrapper.check_redraw_requests(event_loop);
        assert!(wrapper.windows_next_repaint_times.is_empty());
        assert_eq!(
            event_loop.control_flow(),
            ControlFlow::Wait,
            "consumed redraw for a missing window must not leave a busy loop"
        );
        self.checked = true;
        event_loop.exit();
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

#[test]
fn exhausted_repaint_queue_sleeps_and_preserves_future_deadlines() {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    builder.with_any_thread(true);
    let mut event_loop = builder.build().unwrap();
    let mut harness = Harness::default();
    event_loop.run_app_on_demand(&mut harness).unwrap();
    assert!(harness.checked, "real event loop never resumed");
}
