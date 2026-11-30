//! xlr8 — a blazing fast terminal emulator.
//!
//! v0.1.0 only opens an empty window. Rendering, PTY and terminal emulation
//! arrive with `specs/01-mvp-terminal-una-pestana.md`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const APP_NAME: &str = "xlr8";
const DEFAULT_SIZE: LogicalSize<u32> = LogicalSize::new(1024, 640);

#[derive(Default)]
struct App {
    window: Option<Window>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(APP_NAME)
            .with_inner_size(DEFAULT_SIZE);
        match event_loop.create_window(attrs) {
            Ok(window) => self.window = Some(window),
            Err(err) => {
                eprintln!("{APP_NAME}: failed to create window: {err}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let WindowEvent::CloseRequested = event {
            event_loop.exit();
        }
    }
}

fn main() -> Result<(), winit::error::EventLoopError> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut App::default())
}
