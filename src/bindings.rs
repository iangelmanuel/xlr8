//! Fixed keyboard shortcuts, per platform. SPEC 04 maps `config.json` onto
//! [`Action`].

use winit::keyboard::{Key, NamedKey};

use crate::input::Mods;

/// What a shortcut does instead of sending the key to the PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Copy,
    Paste,
    /// Ctrl+C on Windows/Linux: copies if there is a selection, otherwise
    /// the key goes to the PTY as `^C`.
    CopyOrInterrupt,
    OpenSearch,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
}

/// Which modifier set a shortcut uses as its "command" key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platform {
    /// Windows and Linux: Ctrl+Shift.
    Pc,
    /// macOS: Cmd.
    Mac,
}

const PLATFORM: Platform = if cfg!(target_os = "macos") {
    Platform::Mac
} else {
    Platform::Pc
};

/// The shortcut bound to `key` with `mods`, if any.
pub fn default_binding(key: &Key, mods: Mods) -> Option<Action> {
    binding_for(PLATFORM, key, mods)
}

fn binding_for(platform: Platform, key: &Key, mods: Mods) -> Option<Action> {
    let (shift, ctrl, alt, cmd) = (mods.shift(), mods.ctrl(), mods.alt(), mods.super_key());

    // Scrollback: Shift+PgUp/PgDn/Home/End on every platform.
    if let Key::Named(named) = key {
        if shift && !ctrl && !alt && !cmd {
            return match named {
                NamedKey::PageUp => Some(Action::ScrollPageUp),
                NamedKey::PageDown => Some(Action::ScrollPageDown),
                NamedKey::Home => Some(Action::ScrollTop),
                NamedKey::End => Some(Action::ScrollBottom),
                _ => None,
            };
        }
        return None;
    }

    let Key::Character(chars) = key else {
        return None;
    };
    let letter = chars.to_lowercase();
    match platform {
        Platform::Pc => {
            // Alt is excluded so AltGr (Ctrl+Alt) never triggers a shortcut.
            if !ctrl || alt || cmd {
                return None;
            }
            match (letter.as_str(), shift) {
                ("c", true) => Some(Action::Copy),
                ("v", true) => Some(Action::Paste),
                ("f", true) => Some(Action::OpenSearch),
                ("c", false) => Some(Action::CopyOrInterrupt),
                _ => None,
            }
        }
        Platform::Mac => {
            if !cmd || ctrl || alt || shift {
                return None;
            }
            match letter.as_str() {
                "c" => Some(Action::Copy),
                "v" => Some(Action::Paste),
                "f" => Some(Action::OpenSearch),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(shift: bool, ctrl: bool, alt: bool, cmd: bool) -> Mods {
        Mods {
            lshift: shift,
            lctrl: ctrl,
            lalt: alt,
            lsuper: cmd,
            ..Mods::default()
        }
    }

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    const NONE: Mods = Mods {
        lshift: false,
        rshift: false,
        lctrl: false,
        rctrl: false,
        lalt: false,
        ralt: false,
        lsuper: false,
        rsuper: false,
        caps_lock: false,
        num_lock: false,
    };

    #[test]
    fn pc_table() {
        let ctrl_shift = mods(true, true, false, false);
        let ctrl = mods(false, true, false, false);
        // With Shift the logical key is upper case.
        assert_eq!(
            binding_for(Platform::Pc, &ch("C"), ctrl_shift),
            Some(Action::Copy)
        );
        assert_eq!(
            binding_for(Platform::Pc, &ch("V"), ctrl_shift),
            Some(Action::Paste)
        );
        assert_eq!(
            binding_for(Platform::Pc, &ch("F"), ctrl_shift),
            Some(Action::OpenSearch)
        );
        assert_eq!(
            binding_for(Platform::Pc, &ch("c"), ctrl),
            Some(Action::CopyOrInterrupt)
        );
        assert_eq!(binding_for(Platform::Pc, &ch("v"), ctrl), None);
        assert_eq!(binding_for(Platform::Pc, &ch("f"), ctrl), None);
        assert_eq!(binding_for(Platform::Pc, &ch("c"), NONE), None);
        // Cmd shortcuts do nothing on Windows/Linux.
        assert_eq!(
            binding_for(Platform::Pc, &ch("c"), mods(false, false, false, true)),
            None
        );
    }

    #[test]
    fn pc_altgr_is_not_a_shortcut() {
        let altgr = mods(false, true, true, false);
        assert_eq!(binding_for(Platform::Pc, &ch("c"), altgr), None);
        assert_eq!(
            binding_for(Platform::Pc, &ch("C"), mods(true, true, true, false)),
            None
        );
    }

    #[test]
    fn mac_table() {
        let cmd = mods(false, false, false, true);
        assert_eq!(
            binding_for(Platform::Mac, &ch("c"), cmd),
            Some(Action::Copy)
        );
        assert_eq!(
            binding_for(Platform::Mac, &ch("v"), cmd),
            Some(Action::Paste)
        );
        assert_eq!(
            binding_for(Platform::Mac, &ch("f"), cmd),
            Some(Action::OpenSearch)
        );
        // Ctrl+C is always ^C on macOS.
        assert_eq!(
            binding_for(Platform::Mac, &ch("c"), mods(false, true, false, false)),
            None
        );
        assert_eq!(
            binding_for(Platform::Mac, &ch("C"), mods(true, true, false, false)),
            None
        );
    }

    #[test]
    fn scroll_shortcuts_on_every_platform() {
        let shift = mods(true, false, false, false);
        for platform in [Platform::Pc, Platform::Mac] {
            let named = |key| binding_for(platform, &Key::Named(key), shift);
            assert_eq!(named(NamedKey::PageUp), Some(Action::ScrollPageUp));
            assert_eq!(named(NamedKey::PageDown), Some(Action::ScrollPageDown));
            assert_eq!(named(NamedKey::Home), Some(Action::ScrollTop));
            assert_eq!(named(NamedKey::End), Some(Action::ScrollBottom));
            // Without Shift, or with more modifiers, the keys go to the app.
            assert_eq!(
                binding_for(platform, &Key::Named(NamedKey::PageUp), NONE),
                None
            );
            assert_eq!(
                binding_for(
                    platform,
                    &Key::Named(NamedKey::PageUp),
                    mods(true, true, false, false)
                ),
                None
            );
        }
    }
}
