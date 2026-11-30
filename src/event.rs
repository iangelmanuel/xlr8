//! Events sent from background threads (PTY reader) to the event loop.

use crate::clipboard::{ClipboardKind, PasteTarget};

/// Custom winit user event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserEvent {
    /// New PTY bytes were processed into the terminal; request a redraw.
    PtyOutput,
    /// The child process exited; close the window.
    PtyExited,
    /// The child printed the bench end sentinel title (`xlr8 --bench`).
    BenchDone,
    /// Window title set by the child (OSC 0/2).
    Title(String),
    /// The child reset the window title.
    ResetTitle,
    /// BEL.
    Bell,
    /// OSC 52 copy request from the child.
    ClipboardStore(ClipboardKind, String),
    /// Clipboard text read by the clipboard thread for a paste.
    Paste(PasteTarget, String),
}
