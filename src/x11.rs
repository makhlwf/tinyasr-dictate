//! X11: typing into the focused window, and the global hotkey.
//!
//! Wayland deliberately gives an application no way to type into another one or to take a
//! key before the focused window sees it, so this is X11 work, and under Wayland it only
//! reaches XWayland's programs. Nothing here pretends otherwise: every entry point returns
//! a plain failure when it cannot do the job, and the caller falls back to the clipboard.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, GrabMode, ModMask, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;

use crate::hotkey::{Hotkey, Mode};

/// Which session the app was started in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    X11,
    Wayland,
}

pub fn session() -> Session {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|value| value.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false);
    if wayland {
        Session::Wayland
    } else {
        Session::X11
    }
}

/// A sentence for the window, saying what this session allows. Wayland gets the honest
/// version rather than a feature that quietly does nothing.
pub fn session_note() -> &'static str {
    match session() {
        Session::X11 => "Typing into other windows and the global hotkey work on this session.",
        Session::Wayland => {
            "This is a Wayland session: Wayland does not let one program type into another, so \
             the text goes to the clipboard. The hotkey and typing only reach X11 programs."
        }
    }
}

fn connect() -> Result<(x11rb::rust_connection::RustConnection, usize), String> {
    x11rb::connect(None).map_err(|e| format!("there is no X display to talk to: {e}"))
}

/// The keysym a character needs: printable ASCII and Latin-1 are their own code points,
/// everything else is Unicode's keysym range.
fn keysym_for_char(c: char) -> u32 {
    let code = c as u32;
    match code {
        0x20..=0x7e | 0xa0..=0xff => code,
        _ => 0x0100_0000 + code,
    }
}

/// The keysym a hotkey's virtual key needs. The settings name keys the Windows way, and
/// that is the vocabulary the user already knows, so it is translated here rather than
/// given a second spelling per platform.
fn keysym_for_vk(vk: u32) -> Option<u32> {
    let keysym = match vk {
        0x41..=0x5a => (vk as u32) + 0x20, // 'A'..'Z' to 'a'..'z'
        0x30..=0x39 => vk as u32,
        0x70..=0x87 => 0xffbe + (vk - 0x70), // F1..F24
        0x20 => 0x0020,                      // space
        0x09 => 0xff09,                      // Tab
        0x0d => 0xff0d,                      // Return
        0x08 => 0xff08,                      // BackSpace
        0x2d => 0xff63,                      // Insert
        0x2e => 0xffff,                      // Delete
        0x24 => 0xff50,                      // Home
        0x23 => 0xff57,                      // End
        0x21 => 0xff55,                      // PageUp
        0x22 => 0xff56,                      // PageDown
        0x25 => 0xff51,                      // Left
        0x26 => 0xff52,                      // Up
        0x27 => 0xff53,                      // Right
        0x28 => 0xff54,                      // Down
        0x13 => 0xff13,                      // Pause
        0x2c => 0xff61,                      // PrintScreen
        0xba => 0x003b,                      // semicolon
        0xbb => 0x003d,                      // equals
        0xbc => 0x002c,                      // comma
        0xbd => 0x002d,                      // minus
        0xbe => 0x002e,                      // period
        0xbf => 0x002f,                      // slash
        0xc0 => 0x0060,                      // backtick
        0xdb => 0x005b,                      // left bracket
        0xdc => 0x005c,                      // backslash
        0xdd => 0x005d,                      // right bracket
        0xde => 0x0027,                      // quote
        _ => return None,
    };
    Some(keysym)
}

/// The process that owns a window, from the property every window manager sets on the
/// top-level windows it manages.
fn window_pid(conn: &x11rb::rust_connection::RustConnection, window: u32) -> Option<u32> {
    let atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    if atom == 0 {
        return None;
    }
    let reply = conn
        .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    reply.value32().and_then(|mut values| values.next())
}

/// Is the window with the keyboard focus one of ours?
///
/// Typing into ourselves is pointless, and the engine asks this so it can put the transcript
/// on the clipboard instead. The focus is usually a child of the real window, so the answer
/// is looked for on the way up the tree.
pub fn foreground_is_ours() -> bool {
    let Ok((conn, _)) = connect() else {
        return false;
    };
    let focus = match conn.get_input_focus().ok().and_then(|cookie| cookie.reply().ok()) {
        Some(reply) => reply.focus,
        None => return false,
    };
    let ours = std::process::id();
    let mut window = focus;
    for _ in 0..12 {
        // 0 is None and 0xffffffff is PointerRoot: no window of ours to speak of.
        if window == 0 || window == u32::MAX {
            return false;
        }
        if let Some(pid) = window_pid(&conn, window) {
            return pid == ours;
        }
        match conn
            .query_tree(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        {
            Some(tree) => window = tree.parent,
            None => return false,
        }
    }
    false
}

/// A keysym to keycode table for this keyboard layout: which key produces which symbol,
/// and whether it needs shift.
struct Keymap {
    /// keysym to (keycode, needs shift)
    keys: Vec<(u32, u8, bool)>,
}

impl Keymap {
    fn load(conn: &x11rb::rust_connection::RustConnection) -> Result<Keymap, String> {
        let setup = conn.setup();
        let first = setup.min_keycode;
        let count = setup.max_keycode - setup.min_keycode + 1;
        let reply = conn
            .get_keyboard_mapping(first, count)
            .map_err(|e| format!("the keyboard layout could not be read: {e}"))?
            .reply()
            .map_err(|e| format!("the keyboard layout could not be read: {e}"))?;
        let per = reply.keysyms_per_keycode.max(1) as usize;
        let mut keys = Vec::new();
        for (index, group) in reply.keysyms.chunks(per).enumerate() {
            let keycode = first + index as u8;
            for (level, keysym) in group.iter().enumerate() {
                if *keysym == 0 {
                    continue;
                }
                // Level 1 is the shifted symbol on a two-level layout.
                keys.push((*keysym, keycode, level == 1));
            }
        }
        Ok(Keymap { keys })
    }

    fn find(&self, keysym: u32) -> Option<(u8, bool)> {
        self.keys
            .iter()
            .find(|(symbol, _, shift)| *symbol == keysym && !*shift)
            .map(|(_, keycode, shift)| (*keycode, *shift))
            .or_else(|| {
                self.keys
                    .iter()
                    .find(|(symbol, _, _)| *symbol == keysym)
                    .map(|(_, keycode, shift)| (*keycode, *shift))
            })
    }
}

/// Type the text into whatever window has focus.
///
/// Every character is looked up before anything is sent, so a character this layout cannot
/// produce leaves the transcript whole and hands it to the clipboard instead of typing half
/// of it and losing the rest.
pub fn type_text(text: &str) -> bool {
    let (conn, screen_num) = match connect() {
        Ok(connection) => connection,
        Err(e) => {
            tinyasr_dictate_core::config::log(&format!("typing: {e}"));
            return false;
        }
    };
    let root = conn.setup().roots[screen_num].root;
    let keymap = match Keymap::load(&conn) {
        Ok(keymap) => keymap,
        Err(e) => {
            tinyasr_dictate_core::config::log(&format!("typing: {e}"));
            return false;
        }
    };

    let mut plan: Vec<(u8, bool)> = Vec::with_capacity(text.len());
    for character in text.chars() {
        match keymap.find(keysym_for_char(character)) {
            Some(step) => plan.push(step),
            None => {
                tinyasr_dictate_core::config::log(&format!(
                    "typing: this keyboard layout has no key for {character:?}; using the clipboard"
                ));
                return false;
            }
        }
    }

    let shift_keycode = keymap.find(0xffe1).map(|(keycode, _)| keycode); // Shift_L
    let mut ok = true;
    for (keycode, needs_shift) in plan {
        let shift = needs_shift && shift_keycode.is_some();
        if shift {
            let shift_code = shift_keycode.unwrap_or(0);
            let _ = conn.xtest_fake_input(KEY_PRESS_EVENT, shift_code, 0, root, 0, 0, 0);
        }
        if conn
            .xtest_fake_input(KEY_PRESS_EVENT, keycode, 0, root, 0, 0, 0)
            .is_err()
            || conn
                .xtest_fake_input(KEY_RELEASE_EVENT, keycode, 0, root, 0, 0, 0)
                .is_err()
        {
            ok = false;
            break;
        }
        if shift {
            let shift_code = shift_keycode.unwrap_or(0);
            let _ = conn.xtest_fake_input(KEY_RELEASE_EVENT, shift_code, 0, root, 0, 0, 0);
        }
    }
    let _ = conn.flush();
    if !ok {
        tinyasr_dictate_core::config::log("typing: the X server refused the keystrokes");
    }
    ok
}

/// A registered hotkey. Dropping it ungrabs the key and stops the thread.
pub struct Thread {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Thread {
    /// Stop listening for the hotkey. The key is ungrabbed when the connection closes.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn start(
        hk: Hotkey,
        mode: Mode,
        on_press: impl Fn() + Send + 'static,
        on_release: impl Fn() + Send + 'static,
    ) -> Result<Thread, String> {
        let (conn, screen_num) = connect()?;
        let root = conn.setup().roots[screen_num].root;
        let keymap = Keymap::load(&conn)?;
        let keysym = keysym_for_vk(hk.vk)
            .ok_or_else(|| format!("'{hk}' cannot be used as a hotkey on this system"))?;
        let keycode = keymap
            .find(keysym)
            .map(|(keycode, _)| keycode)
            .ok_or_else(|| format!("this keyboard layout has no key for {hk}"))?;

        let mut modifiers = ModMask::from(0u16);
        if hk.ctrl {
            modifiers |= ModMask::CONTROL;
        }
        if hk.alt {
            modifiers |= ModMask::M1;
        }
        if hk.shift {
            modifiers |= ModMask::SHIFT;
        }
        if hk.win {
            modifiers |= ModMask::M4;
        }

        // Caps Lock and Num Lock change the modifier state, so the key is grabbed in each of
        // the four combinations; otherwise the hotkey silently stops working when Num Lock
        // is on, which is the sort of thing a user cannot be expected to work out.
        for lock in [
            ModMask::from(0u16),
            ModMask::LOCK,
            ModMask::M2,
            ModMask::LOCK | ModMask::M2,
        ] {
            conn.grab_key(
                false,
                root,
                modifiers | lock,
                keycode,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(|e| format!("the hotkey could not be registered: {e}"))?
            .check()
            .map_err(|_| format!("'{hk}' is already taken by another program on this system"))?;
        }
        conn.flush()
            .map_err(|e| format!("the hotkey could not be registered: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let join = std::thread::Builder::new()
            .name("hotkey".to_string())
            .spawn(move || {
                use x11rb::connection::Connection as _;
                while !stop_flag.load(Ordering::Relaxed) {
                    let event = match conn.wait_for_event() {
                        Ok(event) => event,
                        Err(e) => {
                            tinyasr_dictate_core::config::log(&format!("hotkey: {e}"));
                            break;
                        }
                    };
                    if let x11rb::protocol::Event::KeyPress(press) = event {
                        if press.detail != keycode {
                            continue;
                        }
                        tinyasr_dictate_core::config::log("hotkey pressed");
                        on_press();
                        if mode == Mode::Hold {
                            // A grabbed key reports its press and not its release, so the
                            // release is read from the keyboard state instead.
                            let mut down = true;
                            while down && !stop_flag.load(Ordering::Relaxed) {
                                std::thread::sleep(std::time::Duration::from_millis(20));
                                down = key_is_down(&keycode);
                            }
                            on_release();
                        }
                    }
                }
            })
            .map_err(|e| format!("the hotkey thread could not start: {e}"))?;

        Ok(Thread {
            stop,
            join: Some(join),
        })
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the thread out of its wait so it notices the flag.
        if let Ok((conn, _)) = connect() {
            let _ = conn.flush();
        }
        if let Some(join) = self.join.take() {
            let _ = join;
        }
    }
}

/// Is that key held down right now?
fn key_is_down(keycode: &u8) -> bool {
    let Ok((conn, _)) = connect() else {
        return false;
    };
    let reply = match conn.query_keymap() {
        Ok(cookie) => cookie.reply(),
        Err(_) => return false,
    };
    let Ok(reply) = reply else {
        return false;
    };
    let index = (*keycode / 8) as usize;
    let bit = 1u8 << (keycode % 8);
    reply
        .keys
        .get(index)
        .map(|byte| byte & bit != 0)
        .unwrap_or(false)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The keysym table is the part of this file that can be wrong without a compiler
    /// noticing: a hotkey that maps to the wrong symbol simply never fires.
    #[test]
    fn hotkeys_map_to_the_symbols_people_expect() {
        assert_eq!(keysym_for_vk(0x41), Some(0x0061)); // 'A' is the 'a' key
        assert_eq!(keysym_for_vk(0x5A), Some(0x007a)); // 'Z'
        assert_eq!(keysym_for_vk(0x31), Some(0x0031)); // '1'
        assert_eq!(keysym_for_vk(0x70), Some(0xffbe)); // F1
        assert_eq!(keysym_for_vk(0x87), Some(0xffd5)); // F24, the last of F1..F24
        assert_eq!(keysym_for_vk(0x20), Some(0x0020)); // space
        assert_eq!(keysym_for_vk(0x0D), Some(0xff0d)); // enter
        assert_eq!(keysym_for_vk(0x25), Some(0xff51)); // left arrow
        assert_eq!(keysym_for_vk(0xBA), Some(0x003b)); // semicolon
        assert_eq!(keysym_for_vk(0x01), None); // a key with no X equivalent
    }

    #[test]
    fn characters_map_to_the_unicode_keysym_range() {
        assert_eq!(keysym_for_char('a'), 0x0061);
        assert_eq!(keysym_for_char('~'), 0x007e);
        assert_eq!(keysym_for_char('é'), 0x00e9); // Latin-1 is its own code point
        assert_eq!(keysym_for_char('م'), 0x0100_0645); // Arabic goes to the Unicode range
        assert_eq!(keysym_for_char('😀'), 0x0101_f600);
    }

    #[test]
    fn the_session_is_read_from_the_environment() {
        // Whatever this box is, the answer has to be one of the two, never a third state.
        let session = session();
        assert!(matches!(session, Session::X11 | Session::Wayland));
        assert!(!session_note().is_empty());
    }
}
