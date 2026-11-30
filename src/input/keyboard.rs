//! xterm/legacy key encoding: the default when no other protocol is active.

use winit::keyboard::{Key, NamedKey};

use super::{KeyInput, KeyboardMode, Mods};

/// How xterm encodes a functional key.
enum Functional {
    /// `CSI <final>`, `SS3 <final>` in app cursor mode, `CSI 1;<mods> <final>`
    /// with modifiers: arrows, Home/End.
    Cursor(u8),
    /// `SS3 <final>`, `CSI 1;<mods> <final>` with modifiers: F1–F4.
    Ss3(u8),
    /// `CSI <code> ~`, `CSI <code>;<mods> ~` with modifiers: editing keys and
    /// F5–F12.
    Tilde(u8),
}

fn functional(key: NamedKey) -> Option<Functional> {
    use Functional::{Cursor, Ss3, Tilde};
    Some(match key {
        NamedKey::ArrowUp => Cursor(b'A'),
        NamedKey::ArrowDown => Cursor(b'B'),
        NamedKey::ArrowRight => Cursor(b'C'),
        NamedKey::ArrowLeft => Cursor(b'D'),
        NamedKey::Home => Cursor(b'H'),
        NamedKey::End => Cursor(b'F'),
        NamedKey::F1 => Ss3(b'P'),
        NamedKey::F2 => Ss3(b'Q'),
        NamedKey::F3 => Ss3(b'R'),
        NamedKey::F4 => Ss3(b'S'),
        NamedKey::Insert => Tilde(2),
        NamedKey::Delete => Tilde(3),
        NamedKey::PageUp => Tilde(5),
        NamedKey::PageDown => Tilde(6),
        NamedKey::F5 => Tilde(15),
        NamedKey::F6 => Tilde(17),
        NamedKey::F7 => Tilde(18),
        NamedKey::F8 => Tilde(19),
        NamedKey::F9 => Tilde(20),
        NamedKey::F10 => Tilde(21),
        NamedKey::F11 => Tilde(23),
        NamedKey::F12 => Tilde(24),
        _ => return None,
    })
}

/// xterm modifier parameter: `1 + Shift(1) + Alt(2) + Ctrl(4)`.
fn modifier_param(mods: Mods) -> u8 {
    1 + u8::from(mods.shift()) + 2 * u8::from(mods.alt()) + 4 * u8::from(mods.ctrl())
}

fn encode_functional(key: Functional, mods: Mods, app_cursor: bool) -> Vec<u8> {
    let param = modifier_param(mods);
    match key {
        Functional::Cursor(fin) | Functional::Ss3(fin) if param > 1 => {
            format!("\x1b[1;{param}{}", fin as char).into_bytes()
        }
        Functional::Cursor(fin) if !app_cursor => vec![0x1b, b'[', fin],
        Functional::Cursor(fin) | Functional::Ss3(fin) => vec![0x1b, b'O', fin],
        Functional::Tilde(code) if param > 1 => format!("\x1b[{code};{param}~").into_bytes(),
        Functional::Tilde(code) => format!("\x1b[{code}~").into_bytes(),
    }
}

/// xterm bytes for a key, or `None` if the key produces no input (bare
/// modifiers, unsupported keys).
pub fn encode_xterm(input: &KeyInput, mode: &KeyboardMode) -> Option<Vec<u8>> {
    if let Key::Named(named) = input.key {
        if let Some(key) = functional(*named) {
            return Some(encode_functional(key, input.mods, mode.app_cursor));
        }
        match named {
            NamedKey::Enter => return Some(b"\r".to_vec()),
            NamedKey::Backspace => return Some(b"\x7f".to_vec()),
            NamedKey::Tab => return Some(b"\t".to_vec()),
            NamedKey::Escape => return Some(b"\x1b".to_vec()),
            _ => {}
        }
    }

    // Ctrl+<letter> → C0 control code (Ctrl+C = 0x03). AltGr on Windows also
    // reports Ctrl, but its keys are not plain ASCII letters, so they fall
    // through to `text` below.
    if input.mods.ctrl() {
        if let Key::Character(chars) = input.key {
            let mut it = chars.chars();
            if let (Some(c), None) = (it.next(), it.next()) {
                if c.is_ascii_alphabetic() {
                    return Some(vec![(c.to_ascii_lowercase() as u8) & 0x1f]);
                }
            }
        }
    }

    input
        .text
        .filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
        .map(|t| t.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{KeyState, Mods};
    use winit::keyboard::KeyLocation;

    const CTRL: Mods = Mods {
        lshift: false,
        rshift: false,
        lctrl: true,
        rctrl: false,
        lalt: false,
        ralt: false,
        lsuper: false,
        rsuper: false,
        caps_lock: false,
        num_lock: false,
    };

    fn encode(key: &Key, text: Option<&str>, mods: Mods, app_cursor: bool) -> Option<Vec<u8>> {
        let input = KeyInput {
            key,
            text,
            physical: None,
            location: KeyLocation::Standard,
            mods,
            state: KeyState::Press,
        };
        let mode = KeyboardMode {
            app_cursor,
            ..KeyboardMode::default()
        };
        encode_xterm(&input, &mode)
    }

    fn named(key: NamedKey) -> Option<Vec<u8>> {
        encode(&Key::Named(key), None, Mods::default(), false)
    }

    #[test]
    fn enter_sends_carriage_return() {
        assert_eq!(named(NamedKey::Enter), Some(b"\r".to_vec()));
    }

    #[test]
    fn backspace_sends_del() {
        assert_eq!(named(NamedKey::Backspace), Some(b"\x7f".to_vec()));
    }

    #[test]
    fn arrows_send_csi_sequences() {
        assert_eq!(named(NamedKey::ArrowUp), Some(b"\x1b[A".to_vec()));
        assert_eq!(named(NamedKey::ArrowDown), Some(b"\x1b[B".to_vec()));
        assert_eq!(named(NamedKey::ArrowRight), Some(b"\x1b[C".to_vec()));
        assert_eq!(named(NamedKey::ArrowLeft), Some(b"\x1b[D".to_vec()));
    }

    #[test]
    fn arrows_in_app_cursor_mode_send_ss3() {
        let up = encode(&Key::Named(NamedKey::ArrowUp), None, Mods::default(), true);
        assert_eq!(up, Some(b"\x1bOA".to_vec()));
    }

    const SHIFT: Mods = Mods {
        lshift: true,
        lctrl: false,
        ..CTRL
    };
    const ALT: Mods = Mods {
        lalt: true,
        lctrl: false,
        ..CTRL
    };

    fn named_with(key: NamedKey, mods: Mods, app_cursor: bool) -> Vec<u8> {
        encode(&Key::Named(key), None, mods, app_cursor).unwrap_or_default()
    }

    #[test]
    fn modifier_param_sums_shift_alt_ctrl() {
        assert_eq!(modifier_param(Mods::default()), 1);
        assert_eq!(modifier_param(SHIFT), 2);
        assert_eq!(modifier_param(ALT), 3);
        assert_eq!(modifier_param(CTRL), 5);
        let all = Mods {
            lshift: true,
            lalt: true,
            ..CTRL
        };
        assert_eq!(modifier_param(all), 8);
        // Right-hand modifiers count the same.
        let rctrl = Mods {
            lctrl: false,
            rctrl: true,
            ..CTRL
        };
        assert_eq!(modifier_param(rctrl), 5);
    }

    #[test]
    fn cursor_keys_with_modifiers() {
        let cases: [(NamedKey, u8); 6] = [
            (NamedKey::ArrowUp, b'A'),
            (NamedKey::ArrowDown, b'B'),
            (NamedKey::ArrowRight, b'C'),
            (NamedKey::ArrowLeft, b'D'),
            (NamedKey::Home, b'H'),
            (NamedKey::End, b'F'),
        ];
        for (key, fin) in cases {
            let fin = fin as char;
            assert_eq!(
                named_with(key, Mods::default(), false),
                format!("\x1b[{fin}").into_bytes()
            );
            assert_eq!(
                named_with(key, Mods::default(), true),
                format!("\x1bO{fin}").into_bytes()
            );
            for (mods, param) in [(SHIFT, 2), (ALT, 3), (CTRL, 5)] {
                let want = format!("\x1b[1;{param}{fin}").into_bytes();
                assert_eq!(named_with(key, mods, false), want, "{key:?} {param}");
                // Modified cursor keys ignore app cursor mode.
                assert_eq!(named_with(key, mods, true), want, "{key:?} {param} app");
            }
        }
    }

    #[test]
    fn ctrl_up_sends_csi_1_5_a() {
        assert_eq!(named_with(NamedKey::ArrowUp, CTRL, false), b"\x1b[1;5A");
    }

    #[test]
    fn f1_to_f4_use_ss3() {
        let cases = [
            (NamedKey::F1, 'P'),
            (NamedKey::F2, 'Q'),
            (NamedKey::F3, 'R'),
            (NamedKey::F4, 'S'),
        ];
        for (key, fin) in cases {
            assert_eq!(
                named_with(key, Mods::default(), false),
                format!("\x1bO{fin}").into_bytes()
            );
            assert_eq!(
                named_with(key, Mods::default(), true),
                format!("\x1bO{fin}").into_bytes()
            );
            for (mods, param) in [(SHIFT, 2), (ALT, 3), (CTRL, 5)] {
                assert_eq!(
                    named_with(key, mods, false),
                    format!("\x1b[1;{param}{fin}").into_bytes(),
                    "{key:?} {param}"
                );
            }
        }
    }

    #[test]
    fn tilde_keys_with_and_without_modifiers() {
        let cases = [
            (NamedKey::Insert, 2),
            (NamedKey::Delete, 3),
            (NamedKey::PageUp, 5),
            (NamedKey::PageDown, 6),
            (NamedKey::F5, 15),
            (NamedKey::F6, 17),
            (NamedKey::F7, 18),
            (NamedKey::F8, 19),
            (NamedKey::F9, 20),
            (NamedKey::F10, 21),
            (NamedKey::F11, 23),
            (NamedKey::F12, 24),
        ];
        for (key, code) in cases {
            assert_eq!(
                named_with(key, Mods::default(), false),
                format!("\x1b[{code}~").into_bytes()
            );
            for (mods, param) in [(SHIFT, 2), (ALT, 3), (CTRL, 5)] {
                assert_eq!(
                    named_with(key, mods, false),
                    format!("\x1b[{code};{param}~").into_bytes(),
                    "{key:?} {param}"
                );
            }
        }
    }

    #[test]
    fn spec_examples() {
        assert_eq!(named_with(NamedKey::F5, SHIFT, false), b"\x1b[15;2~");
        assert_eq!(named_with(NamedKey::F1, Mods::default(), false), b"\x1bOP");
        assert_eq!(named_with(NamedKey::PageUp, ALT, false), b"\x1b[5;3~");
    }

    #[test]
    fn ctrl_c_sends_etx() {
        let key = Key::Character("c".into());
        assert_eq!(encode(&key, Some("\x03"), CTRL, false), Some(vec![0x03]));
    }

    #[test]
    fn printable_text_is_sent_as_utf8() {
        let key = Key::Character("ñ".into());
        assert_eq!(
            encode(&key, Some("ñ"), Mods::default(), false),
            Some("ñ".as_bytes().to_vec())
        );
    }

    #[test]
    fn altgr_text_is_not_treated_as_ctrl() {
        // Spanish layout: AltGr+2 = '@', reported with Ctrl+Alt on Windows.
        let key = Key::Character("@".into());
        let mods = Mods { lalt: true, ..CTRL };
        assert_eq!(encode(&key, Some("@"), mods, false), Some(b"@".to_vec()));
    }
}
