//! xterm/legacy key encoding: the default when no other protocol is active.

use winit::keyboard::{Key, NamedKey};

use super::{KeyInput, KeyboardMode};

/// xterm bytes for a key, or `None` if the key produces no input (bare
/// modifiers, unsupported keys).
pub fn encode_xterm(input: &KeyInput, mode: &KeyboardMode) -> Option<Vec<u8>> {
    if let Key::Named(named) = input.key {
        let cursor =
            |normal: &[u8], app: &[u8]| Some(if mode.app_cursor { app } else { normal }.to_vec());
        match named {
            NamedKey::Enter => return Some(b"\r".to_vec()),
            NamedKey::Backspace => return Some(b"\x7f".to_vec()),
            NamedKey::Tab => return Some(b"\t".to_vec()),
            NamedKey::Escape => return Some(b"\x1b".to_vec()),
            NamedKey::ArrowUp => return cursor(b"\x1b[A", b"\x1bOA"),
            NamedKey::ArrowDown => return cursor(b"\x1b[B", b"\x1bOB"),
            NamedKey::ArrowRight => return cursor(b"\x1b[C", b"\x1bOC"),
            NamedKey::ArrowLeft => return cursor(b"\x1b[D", b"\x1bOD"),
            NamedKey::Home => return cursor(b"\x1b[H", b"\x1bOH"),
            NamedKey::End => return cursor(b"\x1b[F", b"\x1bOF"),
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
