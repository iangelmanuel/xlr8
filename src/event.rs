//! Events sent from background threads (PTY reader) to the event loop.

/// Custom winit user event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserEvent {
    /// New PTY bytes were processed into the terminal; request a redraw.
    PtyOutput,
    /// The child process exited; close the window.
    PtyExited,
    /// The child printed the bench end sentinel title (`xlr8 --bench`).
    BenchDone,
}
