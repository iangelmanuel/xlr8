//! System clipboard access on a dedicated thread.
//!
//! `arboard` calls can block (on X11 reading waits for the selection owner),
//! so they never run on the event loop: requests go over a channel to the
//! `clipboard` thread, which owns the `arboard::Clipboard` (created on first
//! use). If the clipboard is unavailable the thread logs a warning and the
//! request does nothing.

use std::sync::mpsc;
use std::thread;

use winit::event_loop::EventLoopProxy;

use crate::event::UserEvent;

/// Pastes larger than this are written to the PTY from a short-lived
/// thread, so a full PTY cannot block the event loop.
pub const PASTE_THREAD_BYTES: usize = 64 * 1024;

/// Ask before pasting several lines into an app without bracketed paste
/// (configurable in SPEC 04).
pub const PASTE_WARN_MULTILINE: bool = true;

/// Which clipboard a request targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    Clipboard,
    /// X11/Wayland PRIMARY selection; only has an effect on Linux.
    Primary,
}

/// Where pasted text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteTarget {
    Pty,
    /// The search bar query (SPEC 03 step 29).
    #[allow(dead_code)]
    SearchQuery,
}

enum ClipboardRequest {
    Store(ClipboardKind, String),
    Load(ClipboardKind, PasteTarget),
}

/// Handle to the clipboard thread.
pub struct ClipboardWorker {
    tx: mpsc::Sender<ClipboardRequest>,
}

impl ClipboardWorker {
    /// Starts the `clipboard` thread. Text read for a paste comes back as
    /// [`UserEvent::Paste`]. If the thread cannot start, requests are
    /// dropped with a warning.
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self {
        let (tx, rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || run(&rx, &proxy));
        if let Err(err) = spawned {
            log::warn!("clipboard thread failed to start: {err}");
        }
        Self { tx }
    }

    /// Copies `text` to `kind`.
    pub fn store(&self, kind: ClipboardKind, text: String) {
        self.send(ClipboardRequest::Store(kind, text));
    }

    /// Reads `kind` and sends its text to `target` as [`UserEvent::Paste`].
    pub fn load(&self, kind: ClipboardKind, target: PasteTarget) {
        self.send(ClipboardRequest::Load(kind, target));
    }

    fn send(&self, request: ClipboardRequest) {
        if self.tx.send(request).is_err() {
            log::warn!("clipboard thread is not running; request dropped");
        }
    }
}

/// Thread body: serves requests until the app drops its handle.
fn run(rx: &mpsc::Receiver<ClipboardRequest>, proxy: &EventLoopProxy<UserEvent>) {
    let mut clipboard: Option<arboard::Clipboard> = None;
    for request in rx {
        if clipboard.is_none() {
            match arboard::Clipboard::new() {
                Ok(new) => clipboard = Some(new),
                Err(err) => {
                    log::warn!("clipboard unavailable: {err}");
                    continue;
                }
            }
        }
        let Some(clipboard) = clipboard.as_mut() else {
            continue;
        };
        match request {
            ClipboardRequest::Store(kind, text) => {
                if let Err(err) = store(clipboard, kind, text) {
                    log::warn!("copy to {kind:?} failed: {err}");
                }
            }
            ClipboardRequest::Load(kind, target) => match load(clipboard, kind) {
                Ok(text) if !text.is_empty() => {
                    if proxy.send_event(UserEvent::Paste(target, text)).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                // Non-text content (an image) is not an error worth a warning.
                Err(arboard::Error::ContentNotAvailable) => {
                    log::debug!("nothing to paste from {kind:?}");
                }
                Err(err) => log::warn!("paste from {kind:?} failed: {err}"),
            },
        }
    }
}

#[cfg(target_os = "linux")]
fn store(
    clipboard: &mut arboard::Clipboard,
    kind: ClipboardKind,
    text: String,
) -> Result<(), arboard::Error> {
    use arboard::{LinuxClipboardKind, SetExtLinux};
    let target = match kind {
        ClipboardKind::Clipboard => LinuxClipboardKind::Clipboard,
        ClipboardKind::Primary => LinuxClipboardKind::Primary,
    };
    clipboard.set().clipboard(target).text(text)
}

#[cfg(target_os = "linux")]
fn load(clipboard: &mut arboard::Clipboard, kind: ClipboardKind) -> Result<String, arboard::Error> {
    use arboard::{GetExtLinux, LinuxClipboardKind};
    let target = match kind {
        ClipboardKind::Clipboard => LinuxClipboardKind::Clipboard,
        ClipboardKind::Primary => LinuxClipboardKind::Primary,
    };
    clipboard.get().clipboard(target).text()
}

#[cfg(not(target_os = "linux"))]
fn load(clipboard: &mut arboard::Clipboard, kind: ClipboardKind) -> Result<String, arboard::Error> {
    match kind {
        ClipboardKind::Clipboard => clipboard.get_text(),
        ClipboardKind::Primary => Ok(String::new()),
    }
}

#[cfg(not(target_os = "linux"))]
fn store(
    clipboard: &mut arboard::Clipboard,
    kind: ClipboardKind,
    text: String,
) -> Result<(), arboard::Error> {
    match kind {
        ClipboardKind::Clipboard => clipboard.set_text(text),
        // There is no PRIMARY selection outside Linux.
        ClipboardKind::Primary => Ok(()),
    }
}

/// Lines in pasted `text` (`\n` or `\r\n` separated; a trailing line
/// break does not start a new line).
pub fn line_count(text: &str) -> usize {
    text.lines().count()
}

/// Bytes to write to the PTY for pasted `text`.
///
/// Line breaks (`\r\n` and `\n`) become `\r`, as typing Enter would. With
/// bracketed paste the text is wrapped in `ESC[200~` … `ESC[201~` and its
/// `ESC` and `^C` bytes are removed, so pasted text cannot end the paste
/// early and run commands.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return normalized.into_bytes();
    }
    let mut out = Vec::with_capacity(normalized.len() + 12);
    out.extend_from_slice(b"\x1b[200~");
    out.extend(
        normalized
            .bytes()
            .filter(|&byte| byte != 0x1b && byte != 0x03),
    );
    out.extend_from_slice(b"\x1b[201~");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines() {
        assert_eq!(line_count(""), 0);
        assert_eq!(line_count("one"), 1);
        assert_eq!(line_count("one\n"), 1);
        assert_eq!(line_count("a\nb\nc"), 3);
        assert_eq!(line_count("a\r\nb\r\n"), 2);
    }

    #[test]
    fn line_breaks_become_carriage_returns() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(paste_bytes("one line", false), b"one line");
        assert_eq!(paste_bytes("a\r\n\r\n", false), b"a\r\r");
    }

    #[test]
    fn bracketed_paste_wraps_the_text() {
        assert_eq!(paste_bytes("ls\npwd", true), b"\x1b[200~ls\rpwd\x1b[201~");
    }

    #[test]
    fn bracketed_paste_filters_esc_and_ctrl_c() {
        // A paste that tries to close the bracket and run a command.
        let evil = "x\x1b[201~rm -rf ~\x03\n";
        assert_eq!(
            paste_bytes(evil, true),
            b"\x1b[200~x[201~rm -rf ~\r\x1b[201~"
        );
        // Without bracketed paste nothing is filtered (there is no bracket
        // to escape).
        assert_eq!(paste_bytes("a\x1bb", false), b"a\x1bb");
    }
}
