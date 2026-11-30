//! xlr8 — a blazing fast terminal emulator.
//!
//! Implementation in progress per `specs/01-mvp-terminal-una-pestana.md`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bench;
mod bindings;
mod clipboard;
mod config;
mod event;
mod input;
mod links;
mod pointer;
mod renderer;
mod scroll;
mod search;
mod session;
mod shell;

use std::time::Instant;

use winit::event_loop::{ControlFlow, EventLoop};

use crate::app::{App, BenchRun};
use crate::config::Settings;
use crate::config::paths::Paths;
use crate::event::UserEvent;

fn main() -> Result<(), winit::error::EventLoopError> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,xlr8=info"))
        .init();
    let bench = if bench_requested(std::env::args().skip(1)) {
        match bench::prepare_file() {
            Ok(file) => Some(BenchRun::new(file)),
            Err(err) => {
                log::error!("bench: cannot prepare the bench file: {err}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let (paths, settings) = load_settings();
    // First run (directories, schemas, minimal config.json) off the startup path.
    if let Some(paths) = &paths {
        config::init::spawn(paths.clone());
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    if let Some(paths) = paths {
        config::watcher::spawn(paths, event_loop.create_proxy());
    }
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(event_loop.create_proxy(), bench, settings);
    event_loop.run_app(&mut app)
}

/// Reads config.json and the active theme before the first frame; problems
/// are logged and the defaults fill in.
fn load_settings() -> (Option<Paths>, Settings) {
    let started = Instant::now();
    let paths = Paths::detect();
    let (settings, warnings) = config::load_startup(paths.as_ref());
    for warning in &warnings {
        log::warn!("config: {warning}");
    }
    log::debug!(
        "config: startup load took {:?} (theme {:?})",
        started.elapsed(),
        settings.theme.name
    );
    (paths, settings)
}

/// Whether the command line asks for `--bench`. Other arguments are logged
/// and ignored.
fn bench_requested(args: impl Iterator<Item = String>) -> bool {
    let mut bench = false;
    for arg in args {
        if arg == "--bench" {
            bench = true;
        } else {
            log::warn!("ignoring unknown argument {arg:?}");
        }
    }
    bench
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|a| (*a).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn bench_flag_is_detected() {
        assert!(bench_requested(args(&["--bench"])));
        assert!(bench_requested(args(&["--foo", "--bench"])));
        assert!(!bench_requested(args(&[])));
        assert!(!bench_requested(args(&["bench"])));
    }
}
