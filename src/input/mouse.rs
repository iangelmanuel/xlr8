//! Mouse buttons and (in a later step) mouse reporting to applications.

/// A mouse button or wheel direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // built by selection and mouse reporting (SPEC 03 steps 17, 25)
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}
