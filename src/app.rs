//! Application state and winit event handling.

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

use crate::event::UserEvent;
use crate::input::key_to_bytes;
use crate::renderer::{RenderError, Renderer};
use crate::session::{TermSession, TermSize};

const APP_NAME: &str = "xlr8";
const DEFAULT_SIZE: LogicalSize<u32> = LogicalSize::new(1024, 640);

pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    session: Option<TermSession>,
    proxy: EventLoopProxy<UserEvent>,
    modifiers: ModifiersState,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self {
            window: None,
            renderer: None,
            session: None,
            proxy,
            modifiers: ModifiersState::empty(),
        }
    }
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
        let size = TermSize::from_pixels(px.width, px.height, renderer.cell());
        match TermSession::spawn(size, self.proxy.clone()) {
            Ok(session) => self.session = Some(session),
            Err(err) => {
                log::error!("failed to start shell session: {err}");
                event_loop.exit();
                return;
            }
        }
        self.renderer = Some(renderer);
        window.request_redraw();
        self.window = Some(window);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::PtyOutput => {
                if let Some(session) = &self.session {
                    session.ack_output();
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            UserEvent::PtyExited => event_loop.exit(),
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
            WindowEvent::KeyboardInput { event, .. } => {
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
                    if let Some(session) = &mut self.session {
                        if size.width > 0 && size.height > 0 {
                            let cell = renderer.cell();
                            session.resize(TermSize::from_pixels(size.width, size.height, cell));
                        }
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let Some(renderer) = &mut self.renderer else {
                    return;
                };
                if let Some(session) = &self.session {
                    let term = session.term().lock();
                    renderer.update_grid(&term);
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
