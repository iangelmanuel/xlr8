//! Events sent from background threads (PTY reader) to the event loop.

/// Custom winit user event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    dead_code,
    reason = "constructed by the PTY reader thread (SPEC 01, step 6)"
)]
pub enum UserEvent {
    /// New PTY bytes were processed into the terminal; request a redraw.
    PtyOutput,
    /// The child process exited; close the window.
    PtyExited,
}
