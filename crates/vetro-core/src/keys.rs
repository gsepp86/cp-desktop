//! Key events in a backend-independent shape, plus keysym helpers.
//!
//! X11 delivers keycodes that must be resolved against the server's keyboard
//! mapping; Wayland delivers evdev keycodes plus a keymap from the compositor.
//! Both end up as a [`KeyPress`] here.

use xkbcommon::xkb;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyPress {
    pub keysym: u32,
    /// Printable character, if the key produces one.
    pub text: Option<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub pressed: bool,
}

impl KeyPress {
    pub fn is(&self, keysym: u32) -> bool {
        self.keysym == keysym
    }

    pub fn ctrl_char(&self) -> Option<char> {
        if !self.ctrl {
            return None;
        }
        self.text.map(|c| c.to_ascii_lowercase())
    }
}

pub mod sym {
    //! The keysyms the shell reacts to.
    pub const ESCAPE: u32 = 0xff1b;
    pub const RETURN: u32 = 0xff0d;
    pub const KP_ENTER: u32 = 0xff8d;
    pub const TAB: u32 = 0xff09;
    pub const BACKSPACE: u32 = 0xff08;
    pub const DELETE: u32 = 0xffff;
    pub const HOME: u32 = 0xff50;
    pub const END: u32 = 0xff57;
    pub const PAGE_UP: u32 = 0xff55;
    pub const PAGE_DOWN: u32 = 0xff56;
    pub const LEFT: u32 = 0xff51;
    pub const UP: u32 = 0xff52;
    pub const RIGHT: u32 = 0xff53;
    pub const DOWN: u32 = 0xff54;
    pub const SPACE: u32 = 0x20;
    pub const SUPER_L: u32 = 0xffeb;
    pub const F1: u32 = 0xffbe;
}

/// Keysym to character, covering ASCII and Latin-1 (what a search box needs).
pub fn keysym_to_char(keysym: u32) -> Option<char> {
    match keysym {
        0x20..=0x7e => char::from_u32(keysym),
        0x0100_0000..=0x0110_ffff => char::from_u32(keysym & 0xff),
        0x00a0..=0x00ff => char::from_u32(keysym),
        _ => None,
    }
}

/// Translates evdev keycodes using a keymap handed over by a Wayland
/// compositor. The X11 backend resolves the mapping through the X server
/// instead, so it never needs this.
pub struct XkbMapper {
    _context: xkb::Context,
    _keymap: xkb::Keymap,
    state: xkb::State,
}

impl XkbMapper {
    pub fn from_keymap_string(text: &str) -> Option<XkbMapper> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_string(
            &context,
            text.to_string(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::COMPILE_NO_FLAGS,
        )?;
        let state = xkb::State::new(&keymap);
        Some(XkbMapper {
            _context: context,
            _keymap: keymap,
            state,
        })
    }

    /// `keycode` is an evdev keycode, as the Wayland protocol delivers it.
    pub fn handle(&mut self, keycode: u32, pressed: bool) -> KeyPress {
        let code = xkb::Keycode::new(keycode + 8);
        let direction = if pressed {
            xkb::KeyDirection::Down
        } else {
            xkb::KeyDirection::Up
        };
        self.state.update_key(code, direction);
        let keysym: u32 = self.state.key_get_one_sym(code).into();
        let text = if pressed {
            self.state
                .key_get_utf8(code)
                .chars()
                .next()
                .filter(|c| !c.is_control())
        } else {
            None
        };
        KeyPress {
            keysym,
            text,
            ctrl: self
                .state
                .mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE),
            shift: self
                .state
                .mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE),
            alt: self
                .state
                .mod_name_is_active(xkb::MOD_NAME_ALT, xkb::STATE_MODS_EFFECTIVE),
            pressed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_keysyms_are_chars() {
        assert_eq!(keysym_to_char(sym::SPACE), Some(' '));
        assert_eq!(keysym_to_char(0x61), Some('a'));
        assert_eq!(keysym_to_char(sym::ESCAPE), None);
        // `agrave` in the Latin-1 keysym block.
        assert_eq!(keysym_to_char(0x00e0), Some('à'));
        // `agrave` in the Unicode keysym block.
        assert_eq!(keysym_to_char(0x0100_00e0), Some('à'));
    }
}
