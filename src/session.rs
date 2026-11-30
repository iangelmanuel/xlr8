//! Terminal session: PTY + child shell + `alacritty_terminal` emulator.
//!
//! Threads:
//! - reader: reads PTY output, feeds the VT processor, wakes the event loop.
//! - waiter: blocks on the child and reports its exit. Needed because ConPTY
//!   does not close the output pipe when the child exits.
//!
//! Neither thread touches wgpu.

use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, TermMode};

use crate::renderer::CURSOR_BLINK;
use alacritty_terminal::vte::ansi::Processor;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use winit::event_loop::EventLoopProxy;

use crate::event::UserEvent;
use crate::renderer::CellMetrics;

/// Size of the PTY read buffer.
const READ_BUFFER_SIZE: usize = 64 * 1024;

/// PTY writer shared between the event loop (keyboard input) and the reader
/// thread (terminal replies such as cursor position reports).
pub type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

/// Grid size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSize {
    pub cols: usize,
    pub rows: usize,
}

impl TermSize {
    /// Cells that fit in `width`×`height` physical pixels after removing
    /// `padding` px on each side, at least 1×1.
    pub fn from_pixels(width: u32, height: u32, cell: CellMetrics, padding: f32) -> Self {
        let fit = |px: u32, cell_px: f32| {
            let inner = px as f32 - 2.0 * padding;
            if cell_px > 0.0 && inner > 0.0 {
                ((inner / cell_px).floor() as usize).max(1)
            } else {
                1
            }
        };
        Self {
            cols: fit(width, cell.width),
            rows: fit(height, cell.height),
        }
    }

    fn pty_size(self) -> PtySize {
        PtySize {
            rows: u16::try_from(self.rows).unwrap_or(u16::MAX),
            cols: u16::try_from(self.cols).unwrap_or(u16::MAX),
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// Window title (OSC 0/2) that ends `xlr8 --bench`: the bench file prints
/// it last. ConPTY does not close the pipe when the child exits, so EOF
/// cannot mark the end.
pub const BENCH_DONE_TITLE: &str = "xlr8-bench-done";

/// Receives events from `Term`: replies to terminal queries (`PtyWrite`) go
/// back to the PTY, and the bench sentinel title becomes
/// [`UserEvent::BenchDone`]. The rest is ignored.
#[derive(Clone)]
pub struct EventProxy {
    writer: SharedWriter,
    proxy: EventLoopProxy<UserEvent>,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => write_all(&self.writer, text.as_bytes()),
            Event::Title(title)
                if is_bench_done(&title)
                    && self.proxy.send_event(UserEvent::BenchDone).is_err() =>
            {
                log::debug!("event loop closed; bench end not delivered");
            }
            _ => {}
        }
    }
}

/// Whether a window title set by the child is the bench end sentinel.
fn is_bench_done(title: &str) -> bool {
    title == BENCH_DONE_TITLE
}

pub struct TermSession {
    term: Arc<FairMutex<Term<EventProxy>>>,
    writer: SharedWriter,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    output_pending: Arc<AtomicBool>,
    size: TermSize,
}

impl TermSession {
    /// Opens a PTY of `size`, spawns `command` in it and starts the reader
    /// and waiter threads.
    pub fn spawn(
        command: CommandBuilder,
        size: TermSize,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, Box<dyn Error>> {
        let pair = native_pty_system().openpty(size.pty_size())?;
        let mut child = pair.slave.spawn_command(command)?;
        // The slave end belongs to the child now; holding it would delay EOF.
        drop(pair.slave);
        let killer = child.clone_killer();

        let reader = pair.master.try_clone_reader()?;
        let writer: SharedWriter = Arc::new(Mutex::new(pair.master.take_writer()?));
        let mut config = Config::default();
        config.default_cursor_style.blinking = CURSOR_BLINK;
        let term = Arc::new(FairMutex::new(Term::new(
            config,
            &size,
            EventProxy {
                writer: Arc::clone(&writer),
                proxy: proxy.clone(),
            },
        )));
        let output_pending = Arc::new(AtomicBool::new(false));

        {
            let term = Arc::clone(&term);
            let pending = Arc::clone(&output_pending);
            let proxy = proxy.clone();
            thread::Builder::new()
                .name("pty-reader".into())
                .spawn(move || read_loop(reader, &term, &pending, &proxy))?;
        }
        thread::Builder::new()
            .name("pty-waiter".into())
            .spawn(move || {
                match child.wait() {
                    Ok(status) => log::info!("shell exited: {status:?}"),
                    Err(err) => log::warn!("waiting for shell failed: {err}"),
                }
                let _ = proxy.send_event(UserEvent::PtyExited);
            })?;

        log::info!("session started: {}x{}", size.cols, size.rows);
        Ok(Self {
            term,
            writer,
            master: pair.master,
            killer,
            output_pending,
            size,
        })
    }

    /// The emulator state shared with the reader thread.
    /// Current grid size in cells.
    pub fn size(&self) -> TermSize {
        self.size
    }

    pub fn term(&self) -> &FairMutex<Term<EventProxy>> {
        &self.term
    }

    /// Resizes the emulator grid and the PTY. No-op if `size` is unchanged.
    pub fn resize(&mut self, size: TermSize) {
        if size == self.size {
            return;
        }
        log::debug!("resize to {}x{}", size.cols, size.rows);
        self.size = size;
        self.term.lock().resize(size);
        if let Err(err) = self.master.resize(size.pty_size()) {
            log::warn!("PTY resize to {}x{} failed: {err}", size.cols, size.rows);
        }
    }

    /// Sends input bytes (keyboard) to the shell.
    pub fn write(&self, bytes: &[u8]) {
        write_all(&self.writer, bytes);
    }

    /// Whether the terminal is in application cursor mode (DECCKM).
    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    /// Marks the last `PtyOutput` as handled so the reader sends the next one.
    pub fn ack_output(&self) {
        self.output_pending.store(false, Ordering::Release);
    }

    /// Terminates the child process.
    pub fn kill(&mut self) {
        if let Err(err) = self.killer.kill() {
            log::warn!("failed to kill shell: {err}");
        }
    }
}

/// Reader thread body. Feeds PTY bytes to the VT processor and wakes the
/// event loop, coalescing wakeups until the previous one is acknowledged.
fn read_loop(
    mut reader: Box<dyn Read + Send>,
    term: &FairMutex<Term<EventProxy>>,
    pending: &AtomicBool,
    proxy: &EventLoopProxy<UserEvent>,
) {
    let mut processor: Processor = Processor::new();
    let mut buf = vec![0u8; READ_BUFFER_SIZE];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => {
                log::warn!("PTY read failed: {err}");
                break;
            }
        };
        {
            let mut term = term.lock();
            processor.advance(&mut *term, &buf[..n]);
        }
        if !pending.swap(true, Ordering::AcqRel) && proxy.send_event(UserEvent::PtyOutput).is_err()
        {
            // Event loop is gone; nobody is listening.
            return;
        }
    }
    log::info!("PTY reader reached EOF");
    let _ = proxy.send_event(UserEvent::PtyExited);
}

fn write_all(writer: &SharedWriter, bytes: &[u8]) {
    let mut writer = writer.lock().unwrap_or_else(PoisonError::into_inner);
    if let Err(err) = writer.write_all(bytes).and_then(|()| writer.flush()) {
        log::warn!("PTY write failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellMetrics = CellMetrics {
        width: 9.0,
        height: 18.0,
        baseline: 14.0,
        underline_pos: 16.0,
        underline_thickness: 1.0,
        strikeout_pos: 10.0,
    };

    #[test]
    fn only_the_exact_sentinel_title_ends_the_bench() {
        assert!(is_bench_done("xlr8-bench-done"));
        assert!(!is_bench_done("xlr8-bench-done "));
        assert!(!is_bench_done("pwsh"));
        assert!(!is_bench_done(""));
    }

    #[test]
    fn term_size_floors_to_whole_cells() {
        assert_eq!(
            TermSize::from_pixels(1024, 640, CELL, 0.0),
            TermSize {
                cols: 113,
                rows: 35
            }
        );
    }

    #[test]
    fn term_size_is_at_least_one_cell() {
        assert_eq!(
            TermSize::from_pixels(0, 5, CELL, 0.0),
            TermSize { cols: 1, rows: 1 }
        );
        assert_eq!(
            TermSize::from_pixels(6, 6, CELL, 4.0),
            TermSize { cols: 1, rows: 1 }
        );
    }

    #[test]
    fn term_size_subtracts_padding() {
        // 1024 - 8 = 1016 → 112 cols; 640 - 8 = 632 → 35 rows.
        assert_eq!(
            TermSize::from_pixels(1024, 640, CELL, 4.0),
            TermSize {
                cols: 112,
                rows: 35
            }
        );
        // 1.5x: 6 px padding; 1536 - 12 = 1524 / 9 → 169; 960 - 12 = 948 / 18 → 52.
        assert_eq!(
            TermSize::from_pixels(1536, 960, CELL, 6.0),
            TermSize {
                cols: 169,
                rows: 52
            }
        );
    }
}
