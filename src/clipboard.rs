//! System clipboard access on a dedicated thread.
//!
//! `arboard` calls can block (on X11 reading waits for the selection owner),
//! so they never run on the event loop: requests go over a channel to the
//! `clipboard` thread, which owns the `arboard::Clipboard` (created on first
//! use). If the clipboard is unavailable the thread logs a warning and the
//! request does nothing.

use std::sync::mpsc;
use std::thread;

/// Which clipboard a request targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    Clipboard,
    /// X11/Wayland PRIMARY selection; only has an effect on Linux.
    Primary,
}

enum ClipboardRequest {
    Store(ClipboardKind, String),
}

/// Handle to the clipboard thread.
pub struct ClipboardWorker {
    tx: mpsc::Sender<ClipboardRequest>,
}

impl ClipboardWorker {
    /// Starts the `clipboard` thread. If it cannot start, requests are
    /// dropped with a warning.
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || run(&rx));
        if let Err(err) = spawned {
            log::warn!("clipboard thread failed to start: {err}");
        }
        Self { tx }
    }

    /// Copies `text` to `kind`.
    pub fn store(&self, kind: ClipboardKind, text: String) {
        self.send(ClipboardRequest::Store(kind, text));
    }

    fn send(&self, request: ClipboardRequest) {
        if self.tx.send(request).is_err() {
            log::warn!("clipboard thread is not running; request dropped");
        }
    }
}

/// Thread body: serves requests until the app drops its handle.
fn run(rx: &mpsc::Receiver<ClipboardRequest>) {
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
