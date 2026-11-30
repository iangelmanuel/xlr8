//! Keyboard shortcuts: the SPEC 03 defaults per platform plus the overrides
//! of `config.json` (SPEC 04).
//!
//! A shortcut matches the key without modifiers (`key_without_modifiers`)
//! and the exact set of modifiers, so it works the same on every keyboard
//! layout and Ctrl+Alt (AltGr) never triggers a Ctrl shortcut.

use std::collections::HashMap;
use std::fmt;

use winit::keyboard::{Key, NamedKey};

use crate::config::{ConfigWarning, KeybindingsConfig};
use crate::input::Mods;

/// What a shortcut does instead of sending the key to the PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

impl Action {
    /// Every action, in priority order: on a conflict the first one wins.
    pub const ALL: [Action; 8] = [
        Action::Copy,
        Action::Paste,
        Action::CopyOrInterrupt,
        Action::OpenSearch,
        Action::ScrollPageUp,
        Action::ScrollPageDown,
        Action::ScrollTop,
        Action::ScrollBottom,
    ];

    /// Name in `config.json`.
    pub fn name(self) -> &'static str {
        match self {
            Action::Copy => "copy",
            Action::Paste => "paste",
            Action::CopyOrInterrupt => "copy_or_interrupt",
            Action::OpenSearch => "open_search",
            Action::ScrollPageUp => "scroll_page_up",
            Action::ScrollPageDown => "scroll_page_down",
            Action::ScrollTop => "scroll_top",
            Action::ScrollBottom => "scroll_bottom",
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }
}

/// OS whose defaults and `keybindings` section apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    Macos,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Macos
        } else {
            Platform::Linux
        }
    }
}

/// Key of a shortcut, as reported without modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyId {
    /// A character key, lower case.
    Char(char),
    Named(NamedKey),
}

impl KeyId {
    /// The key of a winit event (use `key_without_modifiers`).
    fn from_key(key: &Key) -> Option<Self> {
        match key {
            Key::Named(named) => Some(KeyId::Named(*named)),
            Key::Character(s) => {
                let mut chars = s.chars();
                let c = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                Some(match c.to_lowercase().next().unwrap_or(c) {
                    ' ' => KeyId::Named(NamedKey::Space),
                    c => KeyId::Char(c),
                })
            }
            _ => None,
        }
    }
}

/// Set of modifiers of a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ModMask(u8);

impl ModMask {
    pub const NONE: ModMask = ModMask(0);
    pub const CTRL: ModMask = ModMask(1);
    pub const SHIFT: ModMask = ModMask(2);
    pub const ALT: ModMask = ModMask(4);
    pub const CMD: ModMask = ModMask(8);

    pub const fn with(self, other: ModMask) -> ModMask {
        ModMask(self.0 | other.0)
    }

    pub fn from_mods(mods: Mods) -> ModMask {
        let mut mask = ModMask::NONE;
        for (held, bit) in [
            (mods.ctrl(), ModMask::CTRL),
            (mods.shift(), ModMask::SHIFT),
            (mods.alt(), ModMask::ALT),
            (mods.super_key(), ModMask::CMD),
        ] {
            if held {
                mask = mask.with(bit);
            }
        }
        mask
    }
}

/// Shortcut table: one O(1) lookup per key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    map: HashMap<(KeyId, ModMask), Action>,
}

type Combo = (KeyId, ModMask);

impl Keymap {
    /// The SPEC 03 table of `platform`.
    pub fn defaults(platform: Platform) -> Self {
        Self::build(&default_combos(platform), &mut Vec::new())
    }

    /// The defaults of `platform` with the overrides of `cfg`: the general
    /// map first, then the section of `platform`. Every section is
    /// validated; unknown actions and invalid combinations are warned about
    /// and leave the previous binding.
    pub fn from_config(
        cfg: &KeybindingsConfig,
        platform: Platform,
        warnings: &mut Vec<ConfigWarning>,
    ) -> Self {
        let mut combos = default_combos(platform);
        // The general map first, so the OS section wins over it.
        let sections = [
            ("keybindings".to_owned(), &cfg.all, true),
            (
                "keybindings.windows".to_owned(),
                &cfg.windows,
                platform == Platform::Windows,
            ),
            (
                "keybindings.linux".to_owned(),
                &cfg.linux,
                platform == Platform::Linux,
            ),
            (
                "keybindings.macos".to_owned(),
                &cfg.macos,
                platform == Platform::Macos,
            ),
        ];
        for (prefix, map, applies) in sections {
            for (name, value) in map {
                let path = format!("{prefix}.{name}");
                let Some(action) = Action::from_name(name) else {
                    warnings.push(ConfigWarning::new(path, "unknown action, ignored"));
                    continue;
                };
                let combo = match value {
                    None => None,
                    Some(text) => match parse_combo(text) {
                        Ok(combo) => Some(combo),
                        Err(err) => {
                            warnings.push(ConfigWarning::new(
                                path,
                                format!("{err}; keeping the previous shortcut"),
                            ));
                            continue;
                        }
                    },
                };
                if applies {
                    combos[action_index(action)] = combo;
                }
            }
        }
        Self::build(&combos, warnings)
    }

    /// Map from `combos[i]` (the combination of `Action::ALL[i]`); on a
    /// conflict the earlier action keeps the combination.
    fn build(combos: &[Option<Combo>; 8], warnings: &mut Vec<ConfigWarning>) -> Self {
        let mut map = HashMap::with_capacity(combos.len());
        for (action, combo) in Action::ALL.into_iter().zip(combos) {
            let Some(combo) = *combo else {
                continue;
            };
            if let Some(first) = map.get(&combo) {
                let first: &Action = first;
                warnings.push(ConfigWarning::new(
                    format!("keybindings.{}", action.name()),
                    format!(
                        "{} is already bound to {}; ignored",
                        ComboText(combo),
                        first.name()
                    ),
                ));
                continue;
            }
            map.insert(combo, action);
        }
        Self { map }
    }

    /// The action bound to `key` (the key without modifiers) with exactly
    /// `mods`, if any.
    pub fn lookup(&self, key: &Key, mods: Mods) -> Option<Action> {
        let key = KeyId::from_key(key)?;
        self.map.get(&(key, ModMask::from_mods(mods))).copied()
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::defaults(Platform::current())
    }
}

fn action_index(action: Action) -> usize {
    Action::ALL
        .iter()
        .position(|&a| a == action)
        .unwrap_or_default()
}

/// The SPEC 03 shortcuts, indexed like [`Action::ALL`].
fn default_combos(platform: Platform) -> [Option<Combo>; 8] {
    let ch = |c| KeyId::Char(c);
    let named = KeyId::Named;
    let shift = ModMask::SHIFT;
    let (command, copy_or_interrupt) = match platform {
        Platform::Macos => (ModMask::CMD, None),
        Platform::Windows | Platform::Linux => (
            ModMask::CTRL.with(ModMask::SHIFT),
            Some((ch('c'), ModMask::CTRL)),
        ),
    };
    [
        Some((ch('c'), command)),
        Some((ch('v'), command)),
        copy_or_interrupt,
        Some((ch('f'), command)),
        Some((named(NamedKey::PageUp), shift)),
        Some((named(NamedKey::PageDown), shift)),
        Some((named(NamedKey::Home), shift)),
        Some((named(NamedKey::End), shift)),
    ]
}

/// Parses a combination such as `"ctrl+shift+c"` (case-insensitive):
/// modifiers `ctrl`, `shift`, `alt`/`option`, `cmd`/`super`, then one key.
pub fn parse_combo(s: &str) -> Result<(KeyId, ModMask), String> {
    let lower = s.trim().to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
    // A trailing empty part means the key was "+" itself ("ctrl++").
    let key = match parts.pop() {
        Some("") if parts.last() == Some(&"") => {
            parts.pop();
            "plus"
        }
        Some("") | None => return Err(format!("{s:?} has no key")),
        Some(key) => key,
    };
    let mut mods = ModMask::NONE;
    for part in parts {
        let bit = match part {
            "ctrl" | "control" => ModMask::CTRL,
            "shift" => ModMask::SHIFT,
            "alt" | "option" => ModMask::ALT,
            "cmd" | "super" => ModMask::CMD,
            other => return Err(format!("unknown modifier {other:?} in {s:?}")),
        };
        mods = mods.with(bit);
    }
    let key = parse_key(key).ok_or_else(|| format!("unknown key in {s:?}"))?;
    Ok((key, mods))
}

fn parse_key(key: &str) -> Option<KeyId> {
    let named = |n| Some(KeyId::Named(n));
    match key {
        "pageup" => named(NamedKey::PageUp),
        "pagedown" => named(NamedKey::PageDown),
        "home" => named(NamedKey::Home),
        "end" => named(NamedKey::End),
        "insert" => named(NamedKey::Insert),
        "delete" => named(NamedKey::Delete),
        "up" => named(NamedKey::ArrowUp),
        "down" => named(NamedKey::ArrowDown),
        "left" => named(NamedKey::ArrowLeft),
        "right" => named(NamedKey::ArrowRight),
        "enter" => named(NamedKey::Enter),
        "tab" => named(NamedKey::Tab),
        "escape" => named(NamedKey::Escape),
        "space" => named(NamedKey::Space),
        "backspace" => named(NamedKey::Backspace),
        "plus" => Some(KeyId::Char('+')),
        "minus" => Some(KeyId::Char('-')),
        _ => {
            if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                return function_key(n).map(KeyId::Named);
            }
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() || c.is_ascii_punctuation() => {
                    Some(KeyId::Char(c))
                }
                _ => None,
            }
        }
    }
}

fn function_key(n: u8) -> Option<NamedKey> {
    use NamedKey::*;
    const KEYS: [NamedKey; 24] = [
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20,
        F21, F22, F23, F24,
    ];
    KEYS.get(usize::from(n).checked_sub(1)?).copied()
}

/// A combination written back as text, for warnings.
struct ComboText(Combo);

impl fmt::Display for ComboText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (key, mods) = self.0;
        for (bit, name) in [
            (ModMask::CTRL, "ctrl"),
            (ModMask::SHIFT, "shift"),
            (ModMask::ALT, "alt"),
            (ModMask::CMD, "cmd"),
        ] {
            if mods.0 & bit.0 != 0 {
                write!(f, "{name}+")?;
            }
        }
        match key {
            KeyId::Char(c) => write!(f, "{c}"),
            KeyId::Named(named) => write!(f, "{}", format!("{named:?}").to_lowercase()),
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

    fn keymap(json: &str, platform: Platform) -> (Keymap, Vec<ConfigWarning>) {
        let mut warnings = Vec::new();
        let cfg = crate::config::parse_config(json, &mut warnings).expect("valid JSON");
        let map = Keymap::from_config(&cfg.keybindings, platform, &mut warnings);
        (map, warnings)
    }

    #[test]
    fn pc_defaults_reproduce_spec_03() {
        for platform in [Platform::Windows, Platform::Linux] {
            let map = Keymap::defaults(platform);
            let ctrl_shift = mods(true, true, false, false);
            let ctrl = mods(false, true, false, false);
            assert_eq!(map.lookup(&ch("c"), ctrl_shift), Some(Action::Copy));
            assert_eq!(map.lookup(&ch("v"), ctrl_shift), Some(Action::Paste));
            assert_eq!(map.lookup(&ch("f"), ctrl_shift), Some(Action::OpenSearch));
            assert_eq!(map.lookup(&ch("c"), ctrl), Some(Action::CopyOrInterrupt));
            assert_eq!(map.lookup(&ch("v"), ctrl), None);
            assert_eq!(map.lookup(&ch("f"), ctrl), None);
            assert_eq!(map.lookup(&ch("c"), NONE), None);
            // Cmd shortcuts do nothing on Windows/Linux.
            assert_eq!(map.lookup(&ch("c"), mods(false, false, false, true)), None);
        }
    }

    #[test]
    fn mac_defaults_reproduce_spec_03() {
        let map = Keymap::defaults(Platform::Macos);
        let cmd = mods(false, false, false, true);
        assert_eq!(map.lookup(&ch("c"), cmd), Some(Action::Copy));
        assert_eq!(map.lookup(&ch("v"), cmd), Some(Action::Paste));
        assert_eq!(map.lookup(&ch("f"), cmd), Some(Action::OpenSearch));
        // Ctrl+C is always ^C on macOS.
        assert_eq!(map.lookup(&ch("c"), mods(false, true, false, false)), None);
        assert_eq!(map.lookup(&ch("c"), mods(true, true, false, false)), None);
    }

    #[test]
    fn scroll_defaults_on_every_platform() {
        let shift = mods(true, false, false, false);
        for platform in [Platform::Windows, Platform::Linux, Platform::Macos] {
            let map = Keymap::defaults(platform);
            let named = |key, m| map.lookup(&Key::Named(key), m);
            assert_eq!(named(NamedKey::PageUp, shift), Some(Action::ScrollPageUp));
            assert_eq!(
                named(NamedKey::PageDown, shift),
                Some(Action::ScrollPageDown)
            );
            assert_eq!(named(NamedKey::Home, shift), Some(Action::ScrollTop));
            assert_eq!(named(NamedKey::End, shift), Some(Action::ScrollBottom));
            // Without Shift, or with more modifiers, the keys go to the app.
            assert_eq!(named(NamedKey::PageUp, NONE), None);
            assert_eq!(
                named(NamedKey::PageUp, mods(true, true, false, false)),
                None
            );
        }
    }

    #[test]
    fn altgr_does_not_trigger_ctrl_shortcuts() {
        let map = Keymap::defaults(Platform::Windows);
        assert_eq!(map.lookup(&ch("c"), mods(false, true, true, false)), None);
        assert_eq!(map.lookup(&ch("c"), mods(true, true, true, false)), None);
    }

    #[test]
    fn parse_combo_accepts_the_spec_examples() {
        assert_eq!(
            parse_combo("ctrl+shift+c"),
            Ok((KeyId::Char('c'), ModMask::CTRL.with(ModMask::SHIFT)))
        );
        assert_eq!(parse_combo("CMD+F"), Ok((KeyId::Char('f'), ModMask::CMD)));
        assert_eq!(
            parse_combo("shift+pageup"),
            Ok((KeyId::Named(NamedKey::PageUp), ModMask::SHIFT))
        );
        assert_eq!(
            parse_combo("ctrl+plus"),
            Ok((KeyId::Char('+'), ModMask::CTRL))
        );
        assert_eq!(parse_combo("ctrl++"), Ok((KeyId::Char('+'), ModMask::CTRL)));
        assert_eq!(
            parse_combo("option+super+f12"),
            Ok((KeyId::Named(NamedKey::F12), ModMask::ALT.with(ModMask::CMD)))
        );
        assert_eq!(parse_combo("ctrl+,"), Ok((KeyId::Char(','), ModMask::CTRL)));
        assert_eq!(
            parse_combo("space"),
            Ok((KeyId::Named(NamedKey::Space), ModMask::NONE))
        );
    }

    #[test]
    fn parse_combo_rejects_invalid_input() {
        for bad in [
            "", "ctrl+", "ctrl", "hyper+c", "ctrl+f25", "ctrl+f0", "ctrl+ab", "ctrl+é",
        ] {
            assert!(parse_combo(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn override_moves_a_shortcut() {
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "open_search": "ctrl+f" } }"#,
            Platform::Windows,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let ctrl = mods(false, true, false, false);
        assert_eq!(map.lookup(&ch("f"), ctrl), Some(Action::OpenSearch));
        assert_eq!(map.lookup(&ch("f"), mods(true, true, false, false)), None);
    }

    #[test]
    fn invalid_combo_warns_and_keeps_default() {
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "open_search": "ctrl+nope" } }"#,
            Platform::Windows,
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].path, "keybindings.open_search");
        assert_eq!(
            map.lookup(&ch("f"), mods(true, true, false, false)),
            Some(Action::OpenSearch)
        );
    }

    #[test]
    fn unknown_action_warns() {
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "new_tab": "ctrl+t" } }"#,
            Platform::Windows,
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].path, "keybindings.new_tab");
        assert_eq!(map, Keymap::defaults(Platform::Windows));
    }

    #[test]
    fn null_disables_a_shortcut() {
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "copy_or_interrupt": null } }"#,
            Platform::Windows,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(map.lookup(&ch("c"), mods(false, true, false, false)), None);
    }

    #[test]
    fn os_section_wins_only_on_its_os() {
        let json = r#"{ "keybindings": {
            "macos": { "open_search": "cmd+g" },
            "open_search": "ctrl+f"
        } }"#;
        let (mac, warnings) = keymap(json, Platform::Macos);
        assert!(warnings.is_empty(), "{warnings:?}");
        let cmd = mods(false, false, false, true);
        assert_eq!(mac.lookup(&ch("g"), cmd), Some(Action::OpenSearch));
        assert_eq!(mac.lookup(&ch("f"), mods(false, true, false, false)), None);

        let (pc, _) = keymap(json, Platform::Linux);
        assert_eq!(
            pc.lookup(&ch("f"), mods(false, true, false, false)),
            Some(Action::OpenSearch)
        );
        assert_eq!(pc.lookup(&ch("g"), cmd), None);
    }

    #[test]
    fn other_os_sections_are_still_validated() {
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "macos": { "copy": "cmd+???" } } }"#,
            Platform::Windows,
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].path, "keybindings.macos.copy");
        assert_eq!(map, Keymap::defaults(Platform::Windows));
    }

    #[test]
    fn conflict_keeps_the_first_action() {
        // paste comes before open_search in Action::ALL.
        let (map, warnings) = keymap(
            r#"{ "keybindings": { "open_search": "ctrl+shift+v" } }"#,
            Platform::Windows,
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].path, "keybindings.open_search");
        assert!(warnings[0].message.contains("paste"), "{}", warnings[0]);
        assert_eq!(
            map.lookup(&ch("v"), mods(true, true, false, false)),
            Some(Action::Paste)
        );
        assert_eq!(map.lookup(&ch("f"), mods(true, true, false, false)), None);
    }

    #[test]
    fn character_keys_match_case_insensitively() {
        // Some platforms report the shifted character even without mods.
        let map = Keymap::defaults(Platform::Windows);
        assert_eq!(
            map.lookup(&ch("C"), mods(true, true, false, false)),
            Some(Action::Copy)
        );
    }

    #[test]
    fn action_names_round_trip() {
        for action in Action::ALL {
            assert_eq!(Action::from_name(action.name()), Some(action));
        }
    }
}
