//! xlr8 — a blazing fast terminal emulator.
//!
//! Implementation in progress per `specs/01-mvp-terminal-una-pestana.md`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod event;
mod input;
mod renderer;
mod session;
mod shell;

use winit::event_loop::{ControlFlow, EventLoop};

use crate::app::App;
use crate::event::UserEvent;

fn main() -> Result<(), winit::error::EventLoopError> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,xlr8=info"))
        .init();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(event_loop.create_proxy());
    event_loop.run_app(&mut app)
}
