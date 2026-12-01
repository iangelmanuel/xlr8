//! Terminal session: PTY + child shell + `alacritty_terminal` emulator.
//!
//! Threads:
//! - reader: reads PTY output, feeds the VT processor, wakes the event loop.
//! - waiter: blocks on the child and reports its exit. Needed because ConPTY
//!   does not close the output pipe when the child exits.
//!
//! Neither thread touches wgpu.
//!
//! On Windows the reader also watches for ConPTY's win32-input-mode request
//! (`CSI ?9001h` / `CSI ?9001l`), which `alacritty_terminal` does not track.

use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::ClipboardType;
use alacritty_terminal::term::{Config, Osc52, TermMode};

use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::clipboard::ClipboardKind;
use crate::config::{self as settings, CursorShapeConfig};
use crate::event::UserEvent;
use crate::input::{KeyboardMode, KittyFlags};
use crate::renderer::CellMetrics;
use crate::shell::SessionNotifier;

/// Bytes written per writer lock by [`TermSession::write_in_background`].
const PASTE_CHUNK_BYTES: usize = 4 * 1024;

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

/// A [`SessionNotifier`] with its type erased, so [`TermSession`] and
/// `Term<EventProxy>` do not become generic over it.
pub struct Notifier(Box<dyn ErasedNotifier>);

impl Notifier {
    fn new<N: SessionNotifier>(notifier: N) -> Self {
        Self(Box::new(notifier))
    }

    /// Delivers `event`; `false` if nobody is listening.
    fn notify(&self, event: UserEvent) -> bool {
        self.0.notify_erased(event)
    }
}

impl Clone for Notifier {
    fn clone(&self) -> Self {
        Self(self.0.clone_erased())
    }
}

/// Object-safe form of [`SessionNotifier`] (which is `Clone`).
trait ErasedNotifier: Send {
    fn notify_erased(&self, event: UserEvent) -> bool;
    fn clone_erased(&self) -> Box<dyn ErasedNotifier>;
}

impl<N: SessionNotifier> ErasedNotifier for N {
    fn notify_erased(&self, event: UserEvent) -> bool {
        self.notify(event)
    }

    fn clone_erased(&self) -> Box<dyn ErasedNotifier> {
        Box::new(self.clone())
    }
}

/// Receives events from `Term`: replies to terminal queries (`PtyWrite`) go
/// back to the PTY; title, bell and OSC 52 copy requests go to the event
/// loop, with the bench sentinel title as [`UserEvent::BenchDone`]. The rest
/// is ignored.
#[derive(Clone)]
pub struct EventProxy {
    writer: SharedWriter,
    notifier: Notifier,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        let user_event = match event {
            Event::PtyWrite(text) => {
                write_all(&self.writer, text.as_bytes());
                return;
            }
            Event::Title(title) if is_bench_done(&title) => UserEvent::BenchDone,
            Event::Title(title) => UserEvent::Title(title),
            Event::ResetTitle => UserEvent::ResetTitle,
            Event::Bell => UserEvent::Bell,
            Event::ClipboardStore(kind, text) => {
                let kind = match kind {
                    ClipboardType::Clipboard => ClipboardKind::Clipboard,
                    ClipboardType::Selection => ClipboardKind::Primary,
                };
                UserEvent::ClipboardStore(kind, text)
            }
            Event::ClipboardLoad(kind, _) => {
                log::debug!("OSC 52 clipboard read ({kind:?}) ignored");
                return;
            }
            _ => return,
        };
        if !self.notifier.notify(user_event) {
            log::debug!("event loop closed; terminal event dropped");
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
    /// Whether ConPTY asked for win32-input-mode (`CSI ?9001h`). Written by
    /// the reader thread; always `false` outside Windows.
    win32_input: Arc<AtomicBool>,
    size: TermSize,
}

/// Terminal options from `config.json`: default cursor style (DECSCUSR still
/// overrides it), scrollback and word separators, plus the fixed OSC 52 and
/// kitty keyboard settings.
pub fn term_config(settings: &settings::Config) -> Config {
    Config {
        default_cursor_style: CursorStyle {
            shape: match settings.cursor.shape {
                CursorShapeConfig::Block => CursorShape::Block,
                CursorShapeConfig::Beam => CursorShape::Beam,
                CursorShapeConfig::Underline => CursorShape::Underline,
            },
            blinking: settings.cursor.blink,
        },
        scrolling_history: settings.scrollback_lines,
        semantic_escape_chars: settings.behavior.word_separators.clone(),
        // OSC 52 write-only: a remote app may set the clipboard but never
        // read it (it could steal its contents).
        osc52: Osc52::OnlyCopy,
        // `alacritty_terminal` handles the kitty push/pop/query sequences.
        kitty_keyboard: true,
        ..Config::default()
    }
}

impl TermSession {
    /// Opens a PTY of `size`, spawns `command` in it and starts the reader
    /// and waiter threads, which report through `notifier`.
    pub fn spawn<N: SessionNotifier>(
        command: CommandBuilder,
        size: TermSize,
        notifier: N,
        settings: &settings::Config,
    ) -> Result<Self, Box<dyn Error>> {
        let notifier = Notifier::new(notifier);
        let pair = native_pty_system().openpty(size.pty_size())?;
        let mut child = pair.slave.spawn_command(command)?;
        // The slave end belongs to the child now; holding it would delay EOF.
        drop(pair.slave);
        let killer = child.clone_killer();

        let reader = pair.master.try_clone_reader()?;
        let writer: SharedWriter = Arc::new(Mutex::new(pair.master.take_writer()?));
        let term = Arc::new(FairMutex::new(Term::new(
            term_config(settings),
            &size,
            EventProxy {
                writer: Arc::clone(&writer),
                notifier: notifier.clone(),
            },
        )));
        let output_pending = Arc::new(AtomicBool::new(false));
        let win32_input = Arc::new(AtomicBool::new(false));

        {
            let term = Arc::clone(&term);
            let flags = ReaderFlags {
                pending: Arc::clone(&output_pending),
                win32_input: Arc::clone(&win32_input),
            };
            let notifier = notifier.clone();
            thread::Builder::new()
                .name("pty-reader".into())
                .spawn(move || read_loop(reader, &term, &flags, &notifier))?;
        }
        thread::Builder::new()
            .name("pty-waiter".into())
            .spawn(move || {
                match child.wait() {
                    Ok(status) => log::info!("shell exited: {status:?}"),
                    Err(err) => log::warn!("waiting for shell failed: {err}"),
                }
                notifier.notify(UserEvent::PtyExited);
            })?;

        log::info!("session started: {}x{}", size.cols, size.rows);
        Ok(Self {
            term,
            writer,
            master: pair.master,
            killer,
            output_pending,
            win32_input,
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

    /// Applies the terminal options of `settings` (config reload): default
    /// cursor style, scrollback and word separators. A smaller scrollback
    /// drops the oldest lines.
    pub fn set_options(&self, settings: &settings::Config) {
        self.term.lock().set_options(term_config(settings));
    }

    /// Sends input bytes (keyboard) to the shell.
    pub fn write(&self, bytes: &[u8]) {
        write_all(&self.writer, bytes);
    }

    /// Sends a large paste from a short-lived thread, so a full PTY cannot
    /// block the event loop. The writer lock is taken per chunk: keys typed
    /// meanwhile wait at most one chunk.
    pub fn write_in_background(&self, bytes: Vec<u8>) {
        let writer = Arc::clone(&self.writer);
        let spawned = thread::Builder::new()
            .name("pty-paste".into())
            .spawn(move || {
                for chunk in bytes.chunks(PASTE_CHUNK_BYTES) {
                    write_all(&writer, chunk);
                }
            });
        if let Err(err) = spawned {
            log::warn!("paste thread failed to start: {err}");
        }
    }

    /// Terminal modes that affect key encoding.
    pub fn keyboard_mode(&self) -> KeyboardMode {
        let mode = *self.term.lock().mode();
        KeyboardMode {
            app_cursor: mode.contains(TermMode::APP_CURSOR),
            app_keypad: mode.contains(TermMode::APP_KEYPAD),
            kitty: KittyFlags::from_mode(mode),
            win32_input: self.win32_input.load(Ordering::Acquire),
        }
    }

    /// Current terminal modes (alternate screen, mouse reporting...).
    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    /// Scrolls the viewport through the scrollback. Returns whether it
    /// moved, i.e. whether a redraw is needed.
    pub fn scroll(&self, scroll: Scroll) -> bool {
        scroll_term(&mut self.term.lock(), scroll)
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

/// Atomics the reader thread shares with [`TermSession`].
struct ReaderFlags {
    /// A `PtyOutput` wakeup is in flight.
    pending: Arc<AtomicBool>,
    /// ConPTY asked for win32-input-mode.
    #[cfg_attr(not(windows), allow(dead_code))]
    win32_input: Arc<AtomicBool>,
}

/// Reader thread body. Feeds PTY bytes to the VT processor and wakes the
/// event loop, coalescing wakeups until the previous one is acknowledged.
fn read_loop(
    mut reader: Box<dyn Read + Send>,
    term: &FairMutex<Term<EventProxy>>,
    flags: &ReaderFlags,
    notifier: &Notifier,
) {
    let mut processor: Processor = Processor::new();
    let mut buf = vec![0u8; READ_BUFFER_SIZE];
    #[cfg(windows)]
    let mut win32_scanner = Win32ModeScanner::default();
    let mut kitty_mode = TermMode::empty();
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
        #[cfg(windows)]
        if let Some(on) = win32_scanner.scan(&buf[..n]) {
            if flags.win32_input.swap(on, Ordering::AcqRel) != on {
                log::info!(
                    "ConPTY win32-input-mode {}",
                    if on {
                        "enabled (?9001h)"
                    } else {
                        "disabled (?9001l)"
                    }
                );
            }
        }
        {
            let mut term = term.lock();
            processor.advance(&mut *term, &buf[..n]);
            let kitty = *term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL;
            if kitty != kitty_mode {
                log::debug!("kitty keyboard flags: {kitty_mode:?} -> {kitty:?}");
                kitty_mode = kitty;
            }
        }
        if !flags.pending.swap(true, Ordering::AcqRel) && !notifier.notify(UserEvent::PtyOutput) {
            // Event loop is gone; nobody is listening.
            return;
        }
    }
    log::info!("PTY reader reached EOF");
    notifier.notify(UserEvent::PtyExited);
}

/// `CSI ?9001h`: ConPTY asks for keys as win32 `INPUT_RECORD` sequences.
#[cfg(any(windows, test))]
const WIN32_INPUT_ON: &[u8] = b"\x1b[?9001h";
/// `CSI ?9001l`: back to plain VT input.
#[cfg(any(windows, test))]
const WIN32_INPUT_OFF: &[u8] = b"\x1b[?9001l";
/// Bytes kept between reads: one less than the sequence length, enough to
/// catch a sequence split across two reads.
#[cfg(any(windows, test))]
const WIN32_TAIL: usize = WIN32_INPUT_ON.len() - 1;

/// Finds win32-input-mode requests in PTY output, including sequences split
/// across reads. No allocations: only the last [`WIN32_TAIL`] bytes are kept.
#[cfg(any(windows, test))]
#[derive(Default)]
struct Win32ModeScanner {
    tail: [u8; WIN32_TAIL],
    tail_len: usize,
}

#[cfg(any(windows, test))]
impl Win32ModeScanner {
    /// The mode requested last in `block` (or across the boundary with the
    /// previous block), if any.
    fn scan(&mut self, block: &[u8]) -> Option<bool> {
        // A match inside `joined` straddles the boundary: neither the tail
        // nor the first WIN32_TAIL bytes of the block hold a whole sequence.
        let mut buf = [0u8; 2 * WIN32_TAIL];
        let head = block.len().min(WIN32_TAIL);
        buf[..self.tail_len].copy_from_slice(&self.tail[..self.tail_len]);
        buf[self.tail_len..self.tail_len + head].copy_from_slice(&block[..head]);
        let joined = &buf[..self.tail_len + head];

        let mut result = if self.tail_len > 0 {
            last_win32_request(joined)
        } else {
            None
        };
        if let Some(on) = last_win32_request(block) {
            result = Some(on);
        }

        // Keep the last WIN32_TAIL bytes of everything seen so far.
        let (src, keep) = if block.len() >= WIN32_TAIL {
            (block, WIN32_TAIL)
        } else {
            (joined, joined.len().min(WIN32_TAIL))
        };
        let mut tail = [0u8; WIN32_TAIL];
        tail[..keep].copy_from_slice(&src[src.len() - keep..]);
        self.tail = tail;
        self.tail_len = keep;
        result
    }
}

/// The last `?9001h`/`?9001l` in `bytes`: `Some(true)` for on.
#[cfg(any(windows, test))]
fn last_win32_request(bytes: &[u8]) -> Option<bool> {
    let mut result = None;
    for (i, _) in bytes.iter().enumerate().filter(|(_, b)| **b == 0x1b) {
        let rest = &bytes[i..];
        if rest.starts_with(WIN32_INPUT_ON) {
            result = Some(true);
        } else if rest.starts_with(WIN32_INPUT_OFF) {
            result = Some(false);
        }
    }
    result
}

/// Scrolls `term`'s viewport; `true` if the display offset changed. An
/// unchanged offset marks no damage, so scrolling to the bottom on every
/// key costs nothing when already there.
fn scroll_term<T: EventListener>(term: &mut Term<T>, scroll: Scroll) -> bool {
    let before = term.grid().display_offset();
    term.scroll_display(scroll);
    term.grid().display_offset() != before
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

    /// The default `scrollback_lines`.
    const SCROLLBACK_LINES: usize = 10_000;

    #[test]
    fn term_config_follows_settings() {
        let mut settings = settings::Config::default();
        settings.cursor.shape = CursorShapeConfig::Beam;
        settings.cursor.blink = true;
        settings.scrollback_lines = 100;
        settings.behavior.word_separators = " ".to_owned();
        let config = term_config(&settings);
        assert_eq!(config.default_cursor_style.shape, CursorShape::Beam);
        assert!(config.default_cursor_style.blinking);
        assert_eq!(config.scrolling_history, 100);
        assert_eq!(config.semantic_escape_chars, " ");
        assert_eq!(config.osc52, Osc52::OnlyCopy);
        assert!(config.kitty_keyboard);
    }

    #[test]
    fn default_term_config_matches_v0_4_0() {
        let config = term_config(&settings::Config::default());
        assert_eq!(config.default_cursor_style.shape, CursorShape::Block);
        assert!(!config.default_cursor_style.blinking);
        assert_eq!(config.scrolling_history, SCROLLBACK_LINES);
        assert_eq!(
            config.semantic_escape_chars,
            alacritty_terminal::term::SEMANTIC_ESCAPE_CHARS
        );
    }

    const CELL: CellMetrics = CellMetrics {
        width: 9.0,
        height: 18.0,
        baseline: 14.0,
        underline_pos: 16.0,
        underline_thickness: 1.0,
        strikeout_pos: 10.0,
    };

    /// A `Term` of 10x5 with `lines` lines printed into it.
    fn term_with_lines(lines: usize) -> Term<alacritty_terminal::event::VoidListener> {
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let size = TermSize { cols: 10, rows: 5 };
        let mut term = Term::new(config, &size, alacritty_terminal::event::VoidListener);
        let mut processor: Processor = Processor::new();
        for i in 0..lines {
            processor.advance(&mut term, format!("{i}\r\n").as_bytes());
        }
        term
    }

    #[test]
    fn scroll_moves_through_history_and_back() {
        let mut term = term_with_lines(100);
        assert!(scroll_term(&mut term, Scroll::PageUp));
        // A page is one screen height.
        assert_eq!(term.grid().display_offset(), 5);
        assert!(scroll_term(&mut term, Scroll::Top));
        assert_eq!(term.grid().display_offset(), term.grid().history_size());
        assert!(scroll_term(&mut term, Scroll::Bottom));
        assert_eq!(term.grid().display_offset(), 0);
        // Already at the bottom: nothing moves, no redraw.
        assert!(!scroll_term(&mut term, Scroll::Bottom));
    }

    #[test]
    fn scrollback_keeps_scrollback_lines() {
        let term = term_with_lines(SCROLLBACK_LINES + 500);
        assert_eq!(term.grid().history_size(), SCROLLBACK_LINES);
    }

    /// Records the events a `Term` sends.
    #[derive(Clone, Default)]
    struct Recorder(std::sync::Arc<Mutex<Vec<String>>>);

    impl EventListener for Recorder {
        fn send_event(&self, event: Event) {
            let text = match event {
                Event::ClipboardStore(_, text) => format!("store {text}"),
                Event::ClipboardLoad(..) => "load".to_owned(),
                _ => return,
            };
            self.0.lock().unwrap().push(text);
        }
    }

    #[test]
    fn osc52_is_write_only() {
        let config = Config {
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        let recorder = Recorder::default();
        let mut term = Term::new(config, &TermSize { cols: 10, rows: 3 }, recorder.clone());
        let mut processor: Processor = Processor::new();
        // "aG9sYQ==" is base64 for "hola".
        processor.advance(&mut term, b"\x1b]52;c;aG9sYQ==\x07");
        processor.advance(&mut term, b"\x1b]52;c;?\x07");
        assert_eq!(*recorder.0.lock().unwrap(), ["store hola"]);
    }

    #[test]
    fn win32_mode_found_in_one_block() {
        let mut scanner = Win32ModeScanner::default();
        assert_eq!(scanner.scan(b"abc\x1b[?9001h\x1b[?1004h"), Some(true));
        assert_eq!(scanner.scan(b"plain output"), None);
        assert_eq!(scanner.scan(b"\x1b[?9001l"), Some(false));
    }

    #[test]
    fn win32_mode_last_request_wins() {
        let mut scanner = Win32ModeScanner::default();
        assert_eq!(scanner.scan(b"\x1b[?9001h..\x1b[?9001l"), Some(false));
    }

    #[test]
    fn win32_mode_split_across_blocks() {
        for split in 1..WIN32_INPUT_ON.len() {
            let mut scanner = Win32ModeScanner::default();
            let mut first = b"some output ".to_vec();
            first.extend_from_slice(&WIN32_INPUT_ON[..split]);
            let mut second = WIN32_INPUT_ON[split..].to_vec();
            second.extend_from_slice(b" more");
            assert_eq!(scanner.scan(&first), None, "split {split}");
            assert_eq!(scanner.scan(&second), Some(true), "split {split}");
        }
    }

    #[test]
    fn win32_mode_split_over_one_byte_blocks() {
        let mut scanner = Win32ModeScanner::default();
        let found: Vec<bool> = WIN32_INPUT_OFF
            .iter()
            .filter_map(|byte| scanner.scan(std::slice::from_ref(byte)))
            .collect();
        assert_eq!(found, [false]);
    }

    #[test]
    fn win32_mode_ignores_other_private_modes() {
        let mut scanner = Win32ModeScanner::default();
        assert_eq!(scanner.scan(b"\x1b[?900h\x1b[?90011h"), None);
    }

    #[test]
    fn only_the_exact_sentinel_title_ends_the_bench() {
        assert!(is_bench_done("xlr8-bench-done"));
        assert!(!is_bench_done("xlr8-bench-done "));
        assert!(!is_bench_done("pwsh"));
        assert!(!is_bench_done(""));
    }

    /// Waits up to 10 s for `wanted` on `rx`, skipping other events.
    fn wait_for(rx: &std::sync::mpsc::Receiver<UserEvent>, wanted: &UserEvent) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(event) if event == *wanted => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    #[test]
    fn session_runs_without_a_window_and_reports_exit() {
        let (tx, rx) = std::sync::mpsc::channel();
        let size = TermSize { cols: 80, rows: 24 };
        let mut session = TermSession::spawn(
            crate::shell::default_shell(),
            size,
            tx,
            &settings::Config::default(),
        )
        .expect("default shell starts");
        session.write(b"exit\r");
        let exited = wait_for(&rx, &UserEvent::PtyExited);
        session.kill();
        assert!(exited, "no PtyExited within 10 s");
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
