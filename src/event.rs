//! Events sent from background threads (PTY reader, clipboard, config
//! watcher) to the event loop.

use std::path::PathBuf;
use std::time::Instant;

use crate::clipboard::{ClipboardKind, PasteTarget};
use crate::config::{ConfigWarning, Settings};
use crate::git::GitStatus;

/// Custom winit user event.
#[derive(Debug, Clone, PartialEq)]
pub enum UserEvent {
    /// New PTY bytes were processed into the terminal; request a redraw.
    PtyOutput,
    /// The child process exited; close the window.
    PtyExited,
    /// The session's command log changed (record created or closed, new
    /// cwd). Coalesced like `PtyOutput`.
    CommandLogChanged,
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
    /// config.json or a theme changed: the settings read and resolved by the
    /// watcher thread, their warnings and when the first file event came.
    SettingsReloaded {
        settings: Box<Settings>,
        warnings: Vec<ConfigWarning>,
        changed_at: Instant,
    },
    /// config.json could not be read (syntax or I/O): the last valid
    /// settings stay.
    SettingsError(String),
    /// Background git status query completed for `cwd`.
    GitStatusUpdated {
        generation: u64,
        cwd: PathBuf,
        status: Option<GitStatus>,
    },
}
