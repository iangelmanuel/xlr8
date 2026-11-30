//! Keyboard input: translates winit key events into bytes for the PTY.
//!
//! winit events are converted once into a platform-free [`KeyInput`]; the
//! encoders only see that type, so they can be tested without constructing
//! platform `KeyEvent`s.

mod keyboard;

use winit::event::{ElementState, KeyEvent, Modifiers};
use winit::keyboard::{Key, KeyCode, KeyLocation, ModifiersKeyState, PhysicalKey};

use keyboard::encode_xterm;

/// A key event without platform types.
#[derive(Debug, Clone, Copy)]
pub struct KeyInput<'a> {
    /// winit logical key (layout applied).
    pub key: &'a Key,
    /// Text the key produces, with modifiers and dead keys applied.
    pub text: Option<&'a str>,
    /// Physical key, for kitty's base layout key and win32-input-mode.
    #[allow(dead_code)] // used by the kitty and win32 encoders (SPEC 03 steps 7-8)
    pub physical: Option<KeyCode>,
    /// Standard, left/right or numpad.
    #[allow(dead_code)] // used by the keypad encoder (SPEC 03 step 5)
    pub location: KeyLocation,
    pub mods: Mods,
    #[allow(dead_code)] // used by the kitty encoder (SPEC 03 step 7)
    pub state: KeyState,
}

/// Modifier state with left and right sides kept apart, as
/// win32-input-mode needs them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub lshift: bool,
    pub rshift: bool,
    pub lctrl: bool,
    pub rctrl: bool,
    pub lalt: bool,
    pub ralt: bool,
    pub lsuper: bool,
    pub rsuper: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

impl Mods {
    #[allow(dead_code)] // used by xterm modifiers (SPEC 03 step 3)
    pub fn shift(self) -> bool {
        self.lshift || self.rshift
    }

    pub fn ctrl(self) -> bool {
        self.lctrl || self.rctrl
    }

    #[allow(dead_code)] // used by xterm modifiers (SPEC 03 step 3)
    pub fn alt(self) -> bool {
        self.lalt || self.ralt
    }

    #[allow(dead_code)] // used by bindings and kitty (SPEC 03 steps 6, 9)
    pub fn super_key(self) -> bool {
        self.lsuper || self.rsuper
    }

    /// Converts winit modifiers. When a platform does not report the side
    /// of a held modifier, it counts as the left one. winit 0.30 does not
    /// report Caps Lock or Num Lock, so both stay `false`.
    pub fn from_winit(modifiers: &Modifiers) -> Self {
        let state = modifiers.state();
        let sides = |held: bool, left: ModifiersKeyState, right: ModifiersKeyState| {
            let left = left == ModifiersKeyState::Pressed;
            let right = right == ModifiersKeyState::Pressed;
            match (held, left || right) {
                (false, _) => (false, false),
                (true, true) => (left, right),
                (true, false) => (true, false),
            }
        };
        let (lshift, rshift) = sides(
            state.shift_key(),
            modifiers.lshift_state(),
            modifiers.rshift_state(),
        );
        let (lctrl, rctrl) = sides(
            state.control_key(),
            modifiers.lcontrol_state(),
            modifiers.rcontrol_state(),
        );
        let (lalt, ralt) = sides(
            state.alt_key(),
            modifiers.lalt_state(),
            modifiers.ralt_state(),
        );
        let (lsuper, rsuper) = sides(
            state.super_key(),
            modifiers.lsuper_state(),
            modifiers.rsuper_state(),
        );
        Self {
            lshift,
            rshift,
            lctrl,
            rctrl,
            lalt,
            ralt,
            lsuper,
            rsuper,
            caps_lock: false,
            num_lock: false,
        }
    }
}

/// Press, auto-repeat or release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Press,
    Repeat,
    Release,
}

/// Terminal modes that change how keys are encoded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyboardMode {
    /// DECCKM: arrows and Home/End use their `ESC O` forms.
    pub app_cursor: bool,
    /// DECKPAM: keypad keys use their SS3 forms.
    #[allow(dead_code)] // used by the keypad encoder (SPEC 03 step 5)
    pub app_keypad: bool,
    /// ConPTY asked for win32-input-mode (`CSI ?9001h`).
    #[allow(dead_code)] // used by the win32 encoder (SPEC 03 step 8)
    pub win32_input: bool,
}

/// Bytes to send to the PTY for a key, or `None` if the key produces no
/// input. Precedence: win32-input-mode > kitty > xterm (only xterm so far).
pub fn encode_key(input: &KeyInput, mode: &KeyboardMode) -> Option<Vec<u8>> {
    encode_xterm(input, mode)
}

/// Bytes to send to the PTY for a winit key event.
pub fn key_to_bytes(
    event: &KeyEvent,
    modifiers: &Modifiers,
    mode: &KeyboardMode,
) -> Option<Vec<u8>> {
    let state = match (event.state, event.repeat) {
        (ElementState::Released, _) => KeyState::Release,
        (ElementState::Pressed, true) => KeyState::Repeat,
        (ElementState::Pressed, false) => KeyState::Press,
    };
    // Only presses for now: the kitty encoder (step 7) handles the rest.
    if state == KeyState::Release {
        return None;
    }
    let physical = match event.physical_key {
        PhysicalKey::Code(code) => Some(code),
        PhysicalKey::Unidentified(_) => None,
    };
    let input = KeyInput {
        key: &event.logical_key,
        text: event.text.as_deref(),
        physical,
        location: event.location,
        mods: Mods::from_winit(modifiers),
        state,
    };
    encode_key(&input, mode)
}
