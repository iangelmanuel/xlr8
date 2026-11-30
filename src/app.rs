//! Application state and winit event handling.

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

use crate::event::UserEvent;
use crate::input::key_to_bytes;
use crate::renderer::{RenderError, Renderer, has_damage};
use crate::session::{TermSession, TermSize};
use crate::shell::default_shell;

const APP_NAME: &str = "xlr8";
const DEFAULT_SIZE: LogicalSize<u32> = LogicalSize::new(1024, 640);

/// Refresh rate assumed when the monitor does not report one.
const DEFAULT_REFRESH_MILLIHERTZ: u32 = 60_000;

pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    session: Option<TermSession>,
    proxy: EventLoopProxy<UserEvent>,
    modifiers: ModifiersState,
    /// Minimum time between two frames: one monitor refresh interval.
    frame_interval: Duration,
    /// Start of the last frame, for pacing.
    last_frame: Option<Instant>,
    /// Deferred redraw: fires in `about_to_wait` once this instant passes.
    redraw_at: Option<Instant>,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self {
            window: None,
            renderer: None,
            session: None,
            proxy,
            modifiers: ModifiersState::empty(),
            frame_interval: refresh_interval(None),
            last_frame: None,
            redraw_at: None,
        }
    }

    /// Resizes the terminal grid and PTY to fit `size` physical pixels with
    /// the current cell metrics. Zero sizes (minimized window) are ignored.
    fn resize_session(&mut self, size: PhysicalSize<u32>) {
        let (Some(renderer), Some(session)) = (&self.renderer, &mut self.session) else {
            return;
        };
        if size.width > 0 && size.height > 0 {
            session.resize(TermSize::from_pixels(
                size.width,
                size.height,
                renderer.cell(),
                renderer.padding(),
            ));
        }
    }

    /// Requests a redraw, at most one per refresh interval: immediately if
    /// the last frame is old enough, otherwise deferred to the next slot.
    fn schedule_redraw(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        match frame_deadline(Instant::now(), self.last_frame, self.frame_interval) {
            None => window.request_redraw(),
            Some(at) => self.redraw_at = Some(self.redraw_at.map_or(at, |t| t.min(at))),
        }
    }
}

/// Frame interval for a monitor refresh rate in millihertz (60 Hz if
/// unknown or zero).
fn refresh_interval(millihertz: Option<u32>) -> Duration {
    let mhz = millihertz
        .filter(|mhz| *mhz > 0)
        .unwrap_or(DEFAULT_REFRESH_MILLIHERTZ);
    Duration::from_secs_f64(1000.0 / f64::from(mhz))
}

/// When the next frame may start: `None` if now, otherwise the instant one
/// `interval` after the last frame.
fn frame_deadline(
    now: Instant,
    last_frame: Option<Instant>,
    interval: Duration,
) -> Option<Instant> {
    last_frame
        .map(|last| last + interval)
        .filter(|deadline| *deadline > now)
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(APP_NAME)
            .with_inner_size(DEFAULT_SIZE);
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                log::error!("failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };
        let renderer = match Renderer::new(Arc::clone(&window)) {
            Ok(renderer) => renderer,
            Err(err) => {
                log::error!("failed to initialize GPU renderer: {err}");
                event_loop.exit();
                return;
            }
        };
        let px = window.inner_size();
        let size = TermSize::from_pixels(px.width, px.height, renderer.cell(), renderer.padding());
        match TermSession::spawn(default_shell(), size, self.proxy.clone()) {
            Ok(session) => self.session = Some(session),
            Err(err) => {
                log::error!("failed to start shell session: {err}");
                event_loop.exit();
                return;
            }
        }
        self.renderer = Some(renderer);
        let millihertz = window
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz());
        self.frame_interval = refresh_interval(millihertz);
        log::info!(
            "frame interval: {:.2} ms",
            self.frame_interval.as_secs_f64() * 1000.0
        );
        window.request_redraw();
        self.window = Some(window);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::PtyOutput => {
                let Some(session) = &self.session else {
                    return;
                };
                session.ack_output();
                if let Some(renderer) = &mut self.renderer {
                    renderer.note_activity(Instant::now());
                }
                // Output that changed nothing visible costs no frame.
                if has_damage(&mut session.term().lock()) {
                    self.schedule_redraw();
                }
            }
            UserEvent::PtyExited => event_loop.exit(),
            // Only `xlr8 --bench` prints the sentinel; the bench mode that
            // reacts to it lands in SPEC 02 step 21.
            UserEvent::BenchDone => log::info!("bench sentinel received"),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Wake for a deferred redraw or the next cursor blink phase,
        // whichever comes first; with neither, sleep until the next event.
        let blink_at = self.renderer.as_ref().and_then(Renderer::next_blink);
        let next = [self.redraw_at, blink_at].into_iter().flatten().min();
        match next {
            Some(at) if Instant::now() >= at => {
                self.redraw_at = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(session) = &mut self.session {
                    session.kill();
                }
                event_loop.exit();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(focused) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_focused(focused);
                }
                self.schedule_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.note_activity(Instant::now());
                }
                let Some(session) = &self.session else {
                    return;
                };
                if let Some(bytes) = key_to_bytes(&event, self.modifiers, session.app_cursor()) {
                    session.write(&bytes);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                }
                self.resize_session(size);
                self.schedule_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.set_scale(scale_factor as f32);
                }
                // The cell size changed: refit the grid to the current window.
                // winit sends `Resized` next if the window size changes too.
                if let Some(size) = self.window.as_ref().map(|window| window.inner_size()) {
                    self.resize_session(size);
                }
                self.schedule_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.last_frame = Some(Instant::now());
                self.redraw_at = None;
                let Some(renderer) = &mut self.renderer else {
                    return;
                };
                if let Some(session) = &self.session {
                    let mut term = session.term().lock();
                    renderer.update_grid(&mut term);
                }
                if let Err(RenderError::OutOfMemory) = renderer.render() {
                    log::error!("GPU out of memory, exiting");
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_interval_defaults_to_60_hz() {
        let expected = Duration::from_secs_f64(1.0 / 60.0);
        assert_eq!(refresh_interval(None), expected);
        assert_eq!(refresh_interval(Some(0)), expected);
        assert_eq!(
            refresh_interval(Some(144_000)),
            Duration::from_secs_f64(1.0 / 144.0)
        );
    }

    #[test]
    fn frame_deadline_defers_only_within_interval() {
        let interval = Duration::from_millis(16);
        let start = Instant::now();
        assert_eq!(frame_deadline(start, None, interval), None);
        assert_eq!(
            frame_deadline(start + Duration::from_millis(5), Some(start), interval),
            Some(start + interval)
        );
        assert_eq!(
            frame_deadline(start + interval, Some(start), interval),
            None
        );
        assert_eq!(
            frame_deadline(start + Duration::from_millis(40), Some(start), interval),
            None
        );
    }
}
