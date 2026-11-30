//! kitty keyboard protocol (CSI u).
//!
//! <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>. `alacritty_terminal`
//! tracks the flags the application pushes; this module only encodes keys.
//! Implemented so far: flags 1 (disambiguate) and 8 (all keys as escapes).

use std::ops::BitOr;

use alacritty_terminal::term::TermMode;
use winit::keyboard::{Key, KeyCode, KeyLocation, NamedKey};

use super::keyboard::{ALT_IS_META, printable, single_char};
use super::{KeyInput, KeyState, Mods};

/// Progressive enhancement flags pushed by the application. A plain
/// newtype instead of the `bitflags` crate: five constants do not justify a
/// direct dependency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KittyFlags(u8);

impl KittyFlags {
    pub const DISAMBIGUATE: Self = Self(1);
    pub const EVENT_TYPES: Self = Self(2);
    pub const ALTERNATE_KEYS: Self = Self(4);
    pub const ALL_KEYS_AS_ESC: Self = Self(8);
    pub const ASSOCIATED_TEXT: Self = Self(16);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The flags active in the terminal mode.
    pub fn from_mode(mode: TermMode) -> Self {
        let pairs = [
            (TermMode::DISAMBIGUATE_ESC_CODES, Self::DISAMBIGUATE),
            (TermMode::REPORT_EVENT_TYPES, Self::EVENT_TYPES),
            (TermMode::REPORT_ALTERNATE_KEYS, Self::ALTERNATE_KEYS),
            (TermMode::REPORT_ALL_KEYS_AS_ESC, Self::ALL_KEYS_AS_ESC),
            (TermMode::REPORT_ASSOCIATED_TEXT, Self::ASSOCIATED_TEXT),
        ];
        pairs
            .into_iter()
            .filter(|(mode_bit, _)| mode.contains(*mode_bit))
            .fold(Self::empty(), |acc, (_, flag)| acc | flag)
    }
}

impl BitOr for KittyFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// Modifier bits of the protocol (the parameter is `1 + bits`).
const SHIFT: u8 = 1;
const ALT: u8 = 2;
const CTRL: u8 = 4;
const SUPER: u8 = 8;
const HYPER: u8 = 16;
const META: u8 = 32;
const CAPS_LOCK: u8 = 64;
const NUM_LOCK: u8 = 128;

fn mod_bits(mods: Mods) -> u8 {
    let mut bits = 0;
    for (on, bit) in [
        (mods.shift(), SHIFT),
        (mods.alt(), ALT),
        (mods.ctrl(), CTRL),
        (mods.super_key(), SUPER),
        (mods.caps_lock, CAPS_LOCK),
        (mods.num_lock, NUM_LOCK),
    ] {
        if on {
            bits |= bit;
        }
    }
    bits
}

/// How a key is written in the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KittyKey {
    /// `CSI code[;mods] u`.
    Unicode(u32),
    /// `CSI [number[;mods]] final`: the legacy functional forms. Number 1
    /// is omitted when there are no modifiers (`CSI A`).
    Legacy(u32, u8),
}

/// Code of a functional (non-text) key from the protocol's table, plus the
/// modifier bit the key itself sets, if it is a modifier key.
fn functional(key: NamedKey, location: KeyLocation) -> Option<(KittyKey, u8)> {
    use KittyKey::{Legacy, Unicode};
    let right = location == KeyLocation::Right;
    let side = |left: u32, right_code: u32| if right { right_code } else { left };
    Some(match key {
        NamedKey::Escape => (Unicode(27), 0),
        NamedKey::Enter => (Unicode(13), 0),
        NamedKey::Tab => (Unicode(9), 0),
        NamedKey::Backspace => (Unicode(127), 0),
        NamedKey::Insert => (Legacy(2, b'~'), 0),
        NamedKey::Delete => (Legacy(3, b'~'), 0),
        NamedKey::ArrowLeft => (Legacy(1, b'D'), 0),
        NamedKey::ArrowRight => (Legacy(1, b'C'), 0),
        NamedKey::ArrowUp => (Legacy(1, b'A'), 0),
        NamedKey::ArrowDown => (Legacy(1, b'B'), 0),
        NamedKey::PageUp => (Legacy(5, b'~'), 0),
        NamedKey::PageDown => (Legacy(6, b'~'), 0),
        NamedKey::Home => (Legacy(1, b'H'), 0),
        NamedKey::End => (Legacy(1, b'F'), 0),
        NamedKey::CapsLock => (Unicode(57358), 0),
        NamedKey::ScrollLock => (Unicode(57359), 0),
        NamedKey::NumLock => (Unicode(57360), 0),
        NamedKey::PrintScreen => (Unicode(57361), 0),
        NamedKey::Pause => (Unicode(57362), 0),
        NamedKey::ContextMenu => (Unicode(57363), 0),
        NamedKey::F1 => (Legacy(1, b'P'), 0),
        NamedKey::F2 => (Legacy(1, b'Q'), 0),
        // `CSI R` would clash with the cursor position report.
        NamedKey::F3 => (Legacy(13, b'~'), 0),
        NamedKey::F4 => (Legacy(1, b'S'), 0),
        NamedKey::F5 => (Legacy(15, b'~'), 0),
        NamedKey::F6 => (Legacy(17, b'~'), 0),
        NamedKey::F7 => (Legacy(18, b'~'), 0),
        NamedKey::F8 => (Legacy(19, b'~'), 0),
        NamedKey::F9 => (Legacy(20, b'~'), 0),
        NamedKey::F10 => (Legacy(21, b'~'), 0),
        NamedKey::F11 => (Legacy(23, b'~'), 0),
        NamedKey::F12 => (Legacy(24, b'~'), 0),
        NamedKey::F13 => (Unicode(57376), 0),
        NamedKey::F14 => (Unicode(57377), 0),
        NamedKey::F15 => (Unicode(57378), 0),
        NamedKey::F16 => (Unicode(57379), 0),
        NamedKey::F17 => (Unicode(57380), 0),
        NamedKey::F18 => (Unicode(57381), 0),
        NamedKey::F19 => (Unicode(57382), 0),
        NamedKey::F20 => (Unicode(57383), 0),
        NamedKey::F21 => (Unicode(57384), 0),
        NamedKey::F22 => (Unicode(57385), 0),
        NamedKey::F23 => (Unicode(57386), 0),
        NamedKey::F24 => (Unicode(57387), 0),
        NamedKey::F25 => (Unicode(57388), 0),
        NamedKey::F26 => (Unicode(57389), 0),
        NamedKey::F27 => (Unicode(57390), 0),
        NamedKey::F28 => (Unicode(57391), 0),
        NamedKey::F29 => (Unicode(57392), 0),
        NamedKey::F30 => (Unicode(57393), 0),
        NamedKey::F31 => (Unicode(57394), 0),
        NamedKey::F32 => (Unicode(57395), 0),
        NamedKey::F33 => (Unicode(57396), 0),
        NamedKey::F34 => (Unicode(57397), 0),
        NamedKey::F35 => (Unicode(57398), 0),
        NamedKey::MediaPlay => (Unicode(57428), 0),
        NamedKey::MediaPause => (Unicode(57429), 0),
        NamedKey::MediaPlayPause => (Unicode(57430), 0),
        NamedKey::MediaStop => (Unicode(57432), 0),
        NamedKey::MediaFastForward => (Unicode(57433), 0),
        NamedKey::MediaRewind => (Unicode(57434), 0),
        NamedKey::MediaTrackNext => (Unicode(57435), 0),
        NamedKey::MediaTrackPrevious => (Unicode(57436), 0),
        NamedKey::MediaRecord => (Unicode(57437), 0),
        NamedKey::AudioVolumeDown => (Unicode(57438), 0),
        NamedKey::AudioVolumeUp => (Unicode(57439), 0),
        NamedKey::AudioVolumeMute => (Unicode(57440), 0),
        NamedKey::Shift => (Unicode(side(57441, 57447)), SHIFT),
        NamedKey::Control => (Unicode(side(57442, 57448)), CTRL),
        NamedKey::Alt => (Unicode(side(57443, 57449)), ALT),
        NamedKey::Super => (Unicode(side(57444, 57450)), SUPER),
        NamedKey::Hyper => (Unicode(side(57445, 57451)), HYPER),
        NamedKey::Meta => (Unicode(side(57446, 57452)), META),
        NamedKey::AltGraph => (Unicode(57453), 0),
        _ => return None,
    })
}

/// Code of a keypad key (`KP_*` in the protocol's table), by physical key.
fn keypad(physical: KeyCode) -> Option<u32> {
    Some(match physical {
        KeyCode::Numpad0 => 57399,
        KeyCode::Numpad1 => 57400,
        KeyCode::Numpad2 => 57401,
        KeyCode::Numpad3 => 57402,
        KeyCode::Numpad4 => 57403,
        KeyCode::Numpad5 => 57404,
        KeyCode::Numpad6 => 57405,
        KeyCode::Numpad7 => 57406,
        KeyCode::Numpad8 => 57407,
        KeyCode::Numpad9 => 57408,
        KeyCode::NumpadDecimal => 57409,
        KeyCode::NumpadDivide => 57410,
        KeyCode::NumpadMultiply => 57411,
        KeyCode::NumpadSubtract => 57412,
        KeyCode::NumpadAdd => 57413,
        KeyCode::NumpadEnter => 57414,
        KeyCode::NumpadEqual => 57415,
        _ => return None,
    })
}

/// Keypad code for a key that types a character or Enter on the keypad.
/// With Num Lock off the keypad reports navigation keys, which keep their
/// normal codes.
fn keypad_code(input: &KeyInput) -> Option<u32> {
    if input.location != KeyLocation::Numpad
        || !matches!(input.key, Key::Character(_) | Key::Named(NamedKey::Enter))
    {
        return None;
    }
    keypad(input.physical?)
}

fn write(key: KittyKey, param: u8) -> Vec<u8> {
    match key {
        KittyKey::Unicode(code) if param > 1 => format!("\x1b[{code};{param}u"),
        KittyKey::Unicode(code) => format!("\x1b[{code}u"),
        KittyKey::Legacy(number, fin) if param > 1 => {
            format!("\x1b[{number};{param}{}", fin as char)
        }
        KittyKey::Legacy(1, fin) => format!("\x1b[{}", fin as char),
        KittyKey::Legacy(number, fin) => format!("\x1b[{number}{}", fin as char),
    }
    .into_bytes()
}

/// Bytes for a key under the kitty protocol, or `None` when the key keeps
/// its legacy (xterm) encoding under `flags`.
pub fn encode_kitty(input: &KeyInput, flags: KittyFlags) -> Option<Vec<u8>> {
    encode_with(input, flags, ALT_IS_META)
}

/// [`encode_kitty`] with the platform Meta rule as a parameter, so both
/// rules are tested on every OS.
fn encode_with(input: &KeyInput, flags: KittyFlags, alt_is_meta: bool) -> Option<Vec<u8>> {
    if input.state == KeyState::Release {
        // Releases are only reported with flag 2 (step 7).
        return None;
    }
    let all_keys = flags.contains(KittyFlags::ALL_KEYS_AS_ESC);
    let mut bits = mod_bits(input.mods);

    if all_keys {
        if let Some(code) = keypad_code(input) {
            return Some(write(KittyKey::Unicode(code), 1 + bits));
        }
    }

    if let Key::Named(named) = input.key {
        if let Some((key, own_bit)) = functional(*named, input.location) {
            // A modifier key sets its own bit while pressed.
            bits |= own_bit;
            let modifier_like = own_bit != 0
                || matches!(
                    named,
                    NamedKey::AltGraph
                        | NamedKey::CapsLock
                        | NamedKey::NumLock
                        | NamedKey::ScrollLock
                );
            let legacy = if modifier_like {
                // Modifier and lock keys are only reported with flag 8.
                !all_keys
            } else {
                match key {
                    // Enter, Tab and Backspace keep their legacy bytes
                    // without modifiers, so a shell stays usable if an app
                    // crashes without popping its flags.
                    KittyKey::Unicode(9 | 13 | 127) => !all_keys && bits == 0,
                    // Esc and keys with no legacy encoding (F13+, media
                    // keys) are always reported.
                    KittyKey::Unicode(_) => false,
                    // Legacy functional keys keep xterm's encoding (which
                    // honors DECCKM) when unmodified.
                    KittyKey::Legacy(..) => !all_keys && bits == 0,
                }
            };
            return (!legacy).then(|| write(key, 1 + bits));
        }
    }

    // Text keys. AltGr (Ctrl+Alt on Windows) and macOS Option produce
    // composed text: that text is the key, without those modifiers.
    let composed = printable(input.text).filter(|_| {
        let altgr = input.mods.ctrl() && input.mods.alt();
        let option = input.mods.alt() && !alt_is_meta && !input.mods.ctrl();
        altgr || option
    });
    if let Some(text) = composed {
        if !all_keys {
            return None;
        }
        let mut chars = text.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return None;
        };
        return Some(write(
            KittyKey::Unicode(u32::from(c)),
            1 + (bits & !(CTRL | ALT)),
        ));
    }

    let base = match input.key {
        Key::Named(NamedKey::Space) => ' ',
        key => {
            let c = single_char(key)?;
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(l), None) => l,
                _ => c,
            }
        }
    };
    // Shift alone does not make a text key ambiguous: its text is enough.
    let ambiguous = bits & !(SHIFT | CAPS_LOCK | NUM_LOCK) != 0;
    if !all_keys && !ambiguous {
        return None;
    }
    Some(write(KittyKey::Unicode(u32::from(base)), 1 + bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: KittyFlags = KittyFlags::DISAMBIGUATE;
    const ALL: KittyFlags = KittyFlags(1 | 8);

    fn mods(shift: bool, alt: bool, ctrl: bool) -> Mods {
        Mods {
            lshift: shift,
            lalt: alt,
            lctrl: ctrl,
            ..Mods::default()
        }
    }

    fn enc(key: Key, text: Option<&str>, m: Mods, flags: KittyFlags) -> Option<Vec<u8>> {
        let input = KeyInput {
            key: &key,
            text,
            physical: None,
            location: KeyLocation::Standard,
            mods: m,
            state: KeyState::Press,
        };
        encode_with(&input, flags, true)
    }

    fn named(key: NamedKey, m: Mods, flags: KittyFlags) -> Option<Vec<u8>> {
        enc(Key::Named(key), None, m, flags)
    }

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    fn bytes(s: &str) -> Option<Vec<u8>> {
        Some(s.as_bytes().to_vec())
    }

    #[test]
    fn flags_from_term_mode() {
        assert!(KittyFlags::from_mode(TermMode::empty()).is_empty());
        let mode = TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALL_KEYS_AS_ESC;
        assert_eq!(KittyFlags::from_mode(mode), ALL);
        assert_eq!(
            KittyFlags::from_mode(TermMode::KITTY_KEYBOARD_PROTOCOL),
            KittyFlags(31)
        );
    }

    #[test]
    fn shift_enter_with_disambiguate() {
        assert_eq!(
            named(NamedKey::Enter, mods(true, false, false), D),
            bytes("\x1b[13;2u")
        );
    }

    #[test]
    fn escape_is_always_disambiguated() {
        assert_eq!(
            named(NamedKey::Escape, Mods::default(), D),
            bytes("\x1b[27u")
        );
        assert_eq!(
            named(NamedKey::Escape, mods(false, true, false), D),
            bytes("\x1b[27;3u")
        );
    }

    #[test]
    fn ctrl_and_alt_text_keys_use_csi_u() {
        assert_eq!(
            enc(ch("a"), Some("\x01"), mods(false, false, true), D),
            bytes("\x1b[97;5u")
        );
        assert_eq!(
            enc(ch("b"), Some("b"), mods(false, true, false), D),
            bytes("\x1b[98;3u")
        );
        // Ctrl+Shift+A: the code is the unshifted key.
        assert_eq!(
            enc(ch("A"), None, mods(true, false, true), D),
            bytes("\x1b[97;6u")
        );
        assert_eq!(
            enc(
                Key::Named(NamedKey::Space),
                Some(" "),
                mods(false, false, true),
                D
            ),
            bytes("\x1b[32;5u")
        );
    }

    #[test]
    fn plain_text_stays_legacy_without_flag_8() {
        assert_eq!(enc(ch("a"), Some("a"), Mods::default(), D), None);
        assert_eq!(enc(ch("A"), Some("A"), mods(true, false, false), D), None);
        assert_eq!(named(NamedKey::Enter, Mods::default(), D), None);
        assert_eq!(named(NamedKey::Tab, Mods::default(), D), None);
        assert_eq!(named(NamedKey::Backspace, Mods::default(), D), None);
        assert_eq!(named(NamedKey::ArrowUp, Mods::default(), D), None);
        assert_eq!(named(NamedKey::Shift, mods(true, false, false), D), None);
    }

    #[test]
    fn altgr_text_stays_text() {
        let altgr = Mods {
            lctrl: true,
            ralt: true,
            ..Mods::default()
        };
        assert_eq!(enc(ch("2"), Some("@"), altgr, D), None);
        // With flag 8 the composed character is the key, without Ctrl+Alt.
        assert_eq!(enc(ch("2"), Some("@"), altgr, ALL), bytes("\x1b[64u"));
    }

    #[test]
    fn macos_option_composes() {
        let input = KeyInput {
            key: &ch("2"),
            text: Some("@"),
            physical: None,
            location: KeyLocation::Standard,
            mods: mods(false, true, false),
            state: KeyState::Press,
        };
        assert_eq!(encode_with(&input, D, false), None);
        assert_eq!(encode_with(&input, D, true), bytes("\x1b[50;3u"));
    }

    #[test]
    fn functional_keys_with_modifiers() {
        let ctrl = mods(false, false, true);
        assert_eq!(named(NamedKey::ArrowUp, ctrl, D), bytes("\x1b[1;5A"));
        assert_eq!(named(NamedKey::F3, ctrl, D), bytes("\x1b[13;5~"));
        assert_eq!(named(NamedKey::PageUp, ctrl, D), bytes("\x1b[5;5~"));
        assert_eq!(named(NamedKey::F1, ctrl, D), bytes("\x1b[1;5P"));
        assert_eq!(named(NamedKey::Backspace, ctrl, D), bytes("\x1b[127;5u"));
        assert_eq!(
            named(NamedKey::Tab, mods(true, false, false), D),
            bytes("\x1b[9;2u")
        );
    }

    #[test]
    fn all_keys_as_escapes() {
        assert_eq!(
            enc(ch("a"), Some("a"), Mods::default(), ALL),
            bytes("\x1b[97u")
        );
        assert_eq!(
            enc(ch("A"), Some("A"), mods(true, false, false), ALL),
            bytes("\x1b[97;2u")
        );
        assert_eq!(
            named(NamedKey::Enter, Mods::default(), ALL),
            bytes("\x1b[13u")
        );
        assert_eq!(named(NamedKey::Tab, Mods::default(), ALL), bytes("\x1b[9u"));
        assert_eq!(
            named(NamedKey::Backspace, Mods::default(), ALL),
            bytes("\x1b[127u")
        );
        assert_eq!(
            named(NamedKey::ArrowUp, Mods::default(), ALL),
            bytes("\x1b[A")
        );
        assert_eq!(named(NamedKey::F1, Mods::default(), ALL), bytes("\x1b[P"));
        assert_eq!(named(NamedKey::F3, Mods::default(), ALL), bytes("\x1b[13~"));
        assert_eq!(
            named(NamedKey::Insert, Mods::default(), ALL),
            bytes("\x1b[2~")
        );
        assert_eq!(
            named(NamedKey::F13, Mods::default(), ALL),
            bytes("\x1b[57376u")
        );
    }

    #[test]
    fn modifier_keys_only_with_flag_8() {
        // The pressed modifier sets its own bit even if winit has not
        // reported it yet.
        assert_eq!(
            named(NamedKey::Shift, Mods::default(), ALL),
            bytes("\x1b[57441;2u")
        );
        let input = KeyInput {
            key: &Key::Named(NamedKey::Control),
            text: None,
            physical: None,
            location: KeyLocation::Right,
            mods: Mods::default(),
            state: KeyState::Press,
        };
        assert_eq!(encode_with(&input, ALL, true), bytes("\x1b[57448;5u"));
    }

    #[test]
    fn keypad_keys_with_flag_8() {
        let input = |key: Key, code: KeyCode| (key, code);
        for ((key, code), want) in [
            (input(ch("5"), KeyCode::Numpad5), "\x1b[57404u"),
            (input(ch("+"), KeyCode::NumpadAdd), "\x1b[57413u"),
            (
                input(Key::Named(NamedKey::Enter), KeyCode::NumpadEnter),
                "\x1b[57414u",
            ),
        ] {
            let ki = KeyInput {
                key: &key,
                text: None,
                physical: Some(code),
                location: KeyLocation::Numpad,
                mods: Mods::default(),
                state: KeyState::Press,
            };
            assert_eq!(encode_with(&ki, ALL, true), bytes(want), "{code:?}");
            // Flag 1 alone: keypad text stays text.
            assert_eq!(encode_with(&ki, D, true), None, "{code:?}");
        }
    }
}
