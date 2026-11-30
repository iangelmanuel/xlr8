//! System clipboard access.

/// Which clipboard a request targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    Clipboard,
    /// X11/Wayland PRIMARY selection; only has an effect on Linux.
    Primary,
}
