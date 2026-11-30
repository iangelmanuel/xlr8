//! Mouse buttons and mouse reporting to applications (modes 1000/1002/1003
//! with the normal, UTF-8 (1005) and SGR (1006) encodings).

// Wired to the app in SPEC 03 step 25.
#![allow(dead_code)]

use alacritty_terminal::term::TermMode;

use super::Mods;

/// A mouse button or wheel direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

/// One mouse event to report. `col` and `line` are 0-based viewport
/// coordinates; reports use 1-based ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseReport {
    /// `None` for motion with no button held.
    pub button: Option<MouseButton>,
    pub action: MouseAction,
    pub col: usize,
    pub line: usize,
    pub mods: Mods,
}

/// Largest 1-based coordinate of the normal encoding (`32 + 223 = 255`).
const NORMAL_MAX: usize = 223;
/// Largest 1-based coordinate of the UTF-8 encoding (two-byte UTF-8).
const UTF8_MAX: usize = 2015;

/// Button code without modifiers or motion.
fn button_code(button: Option<MouseButton>) -> u32 {
    match button {
        Some(MouseButton::Left) => 0,
        Some(MouseButton::Middle) => 1,
        Some(MouseButton::Right) => 2,
        None => 3,
        Some(MouseButton::WheelUp) => 64,
        Some(MouseButton::WheelDown) => 65,
        Some(MouseButton::WheelLeft) => 66,
        Some(MouseButton::WheelRight) => 67,
    }
}

/// Shift +4, Alt +8, Ctrl +16.
fn mod_bits(mods: Mods) -> u32 {
    u32::from(mods.shift()) * 4 + u32::from(mods.alt()) * 8 + u32::from(mods.ctrl()) * 16
}

/// Bytes reporting `report` in the encoding `mode` selects (SGR > UTF-8 >
/// normal), or `None` if it cannot be encoded (coordinates out of range,
/// wheel release).
pub fn encode_mouse(report: &MouseReport, mode: TermMode) -> Option<Vec<u8>> {
    let is_wheel = matches!(
        report.button,
        Some(
            MouseButton::WheelUp
                | MouseButton::WheelDown
                | MouseButton::WheelLeft
                | MouseButton::WheelRight
        )
    );
    if is_wheel && report.action != MouseAction::Press {
        return None;
    }
    let motion = if report.action == MouseAction::Motion {
        32
    } else {
        0
    };
    let col = report.col + 1;
    let line = report.line + 1;

    if mode.contains(TermMode::SGR_MOUSE) {
        let code = button_code(report.button) + mod_bits(report.mods) + motion;
        let fin = if report.action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{col};{line}{fin}").into_bytes());
    }

    // The legacy encodings report a release as button 3.
    let button = if report.action == MouseAction::Release {
        None
    } else {
        report.button
    };
    let code = 32 + button_code(button) + mod_bits(report.mods) + motion;
    let mut out = b"\x1b[M".to_vec();
    if mode.contains(TermMode::UTF8_MOUSE) {
        if col > UTF8_MAX || line > UTF8_MAX {
            return None;
        }
        for value in [code, 32 + col as u32, 32 + line as u32] {
            let c = char::from_u32(value)?;
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    } else {
        if col > NORMAL_MAX || line > NORMAL_MAX {
            return None;
        }
        out.extend([code as u8, (32 + col) as u8, (32 + line) as u8]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(
        button: Option<MouseButton>,
        action: MouseAction,
        col: usize,
        line: usize,
    ) -> MouseReport {
        MouseReport {
            button,
            action,
            col,
            line,
            mods: Mods::default(),
        }
    }

    const LEFT: Option<MouseButton> = Some(MouseButton::Left);

    fn sgr(r: &MouseReport) -> Option<Vec<u8>> {
        encode_mouse(r, TermMode::SGR_MOUSE | TermMode::MOUSE_REPORT_CLICK)
    }

    #[test]
    fn sgr_press_and_release() {
        assert_eq!(
            sgr(&report(LEFT, MouseAction::Press, 0, 0)),
            Some(b"\x1b[<0;1;1M".to_vec())
        );
        assert_eq!(
            sgr(&report(LEFT, MouseAction::Release, 0, 0)),
            Some(b"\x1b[<0;1;1m".to_vec())
        );
        assert_eq!(
            sgr(&report(Some(MouseButton::Right), MouseAction::Press, 9, 4)),
            Some(b"\x1b[<2;10;5M".to_vec())
        );
    }

    #[test]
    fn sgr_wheel_and_motion() {
        let up = report(Some(MouseButton::WheelUp), MouseAction::Press, 0, 0);
        assert_eq!(sgr(&up), Some(b"\x1b[<64;1;1M".to_vec()));
        let right = report(Some(MouseButton::WheelRight), MouseAction::Press, 0, 0);
        assert_eq!(sgr(&right), Some(b"\x1b[<67;1;1M".to_vec()));
        // Wheels have no release.
        let up_release = report(Some(MouseButton::WheelUp), MouseAction::Release, 0, 0);
        assert_eq!(sgr(&up_release), None);
        // Drag with the left button: 0 + 32.
        assert_eq!(
            sgr(&report(LEFT, MouseAction::Motion, 2, 3)),
            Some(b"\x1b[<32;3;4M".to_vec())
        );
        // Motion with no button: 3 + 32.
        assert_eq!(
            sgr(&report(None, MouseAction::Motion, 0, 0)),
            Some(b"\x1b[<35;1;1M".to_vec())
        );
    }

    #[test]
    fn modifiers_add_to_the_button() {
        let mut ctrl = report(LEFT, MouseAction::Press, 0, 0);
        ctrl.mods.lctrl = true;
        assert_eq!(sgr(&ctrl), Some(b"\x1b[<16;1;1M".to_vec()));
        let mut all = ctrl;
        all.mods.lshift = true;
        all.mods.lalt = true;
        assert_eq!(sgr(&all), Some(b"\x1b[<28;1;1M".to_vec()));
    }

    #[test]
    fn sgr_has_no_coordinate_limit() {
        assert_eq!(
            sgr(&report(LEFT, MouseAction::Press, 4999, 0)),
            Some(b"\x1b[<0;5000;1M".to_vec())
        );
    }

    #[test]
    fn normal_encoding() {
        let mode = TermMode::MOUSE_REPORT_CLICK;
        assert_eq!(
            encode_mouse(&report(LEFT, MouseAction::Press, 0, 0), mode),
            Some(vec![0x1b, b'[', b'M', 32, 33, 33])
        );
        // Release is button 3.
        assert_eq!(
            encode_mouse(&report(LEFT, MouseAction::Release, 0, 0), mode),
            Some(vec![0x1b, b'[', b'M', 35, 33, 33])
        );
        // Column 223 is the last one that fits; 224 is not reported.
        assert_eq!(
            encode_mouse(&report(LEFT, MouseAction::Press, 222, 0), mode),
            Some(vec![0x1b, b'[', b'M', 32, 255, 33])
        );
        assert_eq!(
            encode_mouse(&report(LEFT, MouseAction::Press, 223, 0), mode),
            None
        );
    }

    #[test]
    fn utf8_encoding_reaches_column_300() {
        let mode = TermMode::MOUSE_REPORT_CLICK | TermMode::UTF8_MOUSE;
        let bytes = encode_mouse(&report(LEFT, MouseAction::Press, 299, 0), mode).unwrap();
        let mut want = vec![0x1b, b'[', b'M', 32];
        // 32 + 300 = 332 = U+014C, two UTF-8 bytes.
        want.extend_from_slice("\u{14c}".as_bytes());
        want.push(33);
        assert_eq!(bytes, want);
        assert_eq!(
            encode_mouse(&report(LEFT, MouseAction::Press, UTF8_MAX, 0), mode),
            None
        );
    }
}
