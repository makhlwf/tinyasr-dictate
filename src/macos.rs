//! macOS: typing into the focused window, the global hotkey, and the permission both need.
//!
//! macOS will not let one program type into another, or watch keys pressed elsewhere, unless
//! the user has granted Accessibility. That is one switch for both, so the app asks once,
//! says plainly what it is for, and opens the right pane of System Settings rather than
//! sending the user hunting. Everything here is plain C FFI against the system frameworks:
//! no extra crates, nothing to keep in step with a wrapper.
//!
//! Written against the documented C interfaces. It has not been run on a Mac yet.

use std::ffi::c_void;
use std::os::raw::{c_char, c_long};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::hotkey::{Hotkey, Mode};

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFAllocatorRef = *const c_void;
type CFMachPortRef = *const c_void;
type CFRunLoopRef = *const c_void;
type CFRunLoopSourceRef = *const c_void;
type CGEventRef = *const c_void;
type CGEventTapProxy = *const c_void;
type AXUIElementRef = *const c_void;

const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const CG_SESSION_EVENT_TAP: u32 = 1;
const CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;
const CG_KEY_DOWN: u64 = 10;
const CG_KEY_UP: u64 = 11;
const CG_FLAG_SHIFT: u64 = 0x0002_0000;
const CG_FLAG_CONTROL: u64 = 0x0004_0000;
const CG_FLAG_ALTERNATE: u64 = 0x0008_0000;
const CG_FLAG_COMMAND: u64 = 0x0010_0000;
const CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventCreateKeyboardEvent(source: CFTypeRef, virtual_key: u16, key_down: bool) -> CGEventRef;
    fn CGEventKeyboardSetUnicodeString(event: CGEventRef, length: usize, text: *const u16);
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(CGEventTapProxy, u64, CGEventRef, *mut c_void) -> CGEventRef,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> i32;
    fn CFStringCreateWithCString(
        alloc: CFAllocatorRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFRelease(value: CFTypeRef);
    fn CFMachPortCreateRunLoopSource(
        alloc: CFAllocatorRef,
        port: CFMachPortRef,
        order: c_long,
    ) -> CFRunLoopSourceRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopAddSource(run_loop: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
    fn CFRunLoopRun();
    static kCFRunLoopCommonModes: CFStringRef;
}

/// Has the user allowed this app to control the computer?
pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// A sentence for the window, so the reason for the permission is not a mystery.
pub fn permission_note() -> &'static str {
    if trusted() {
        "Typing into other apps and the global hotkey work: Accessibility is allowed for this app."
    } else {
        "macOS needs this app allowed under Privacy and Security, Accessibility, before it can \
         type into other apps or take the hotkey. The window has a button that opens that pane."
    }
}

/// Open the Accessibility pane, where the switch lives.
pub fn open_permission_settings() -> bool {
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// The macOS virtual key code for a key the settings name the Windows way.
fn keycode_for_vk(vk: u32) -> Option<u16> {
    let code = match vk {
        // Letters, in the order Apple assigns them.
        0x41 => 0,   // A
        0x53 => 1,   // S
        0x44 => 2,   // D
        0x46 => 3,   // F
        0x48 => 4,   // H
        0x47 => 5,   // G
        0x5A => 6,   // Z
        0x58 => 7,   // X
        0x43 => 8,   // C
        0x56 => 9,   // V
        0x42 => 11,  // B
        0x51 => 12,  // Q
        0x57 => 13,  // W
        0x45 => 14,  // E
        0x52 => 15,  // R
        0x59 => 16,  // Y
        0x54 => 17,  // T
        0x31 => 18,  // 1
        0x32 => 19,  // 2
        0x33 => 20,  // 3
        0x34 => 21,  // 4
        0x36 => 22,  // 6
        0x35 => 23,  // 5
        0x39 => 25,  // 9
        0x37 => 26,  // 7
        0x38 => 28,  // 8
        0x30 => 29,  // 0
        0x4F => 31,  // O
        0x55 => 32,  // U
        0x49 => 34,  // I
        0x50 => 35,  // P
        0x4C => 37,  // L
        0x4A => 38,  // J
        0x4B => 40,  // K
        0x4E => 45,  // N
        0x4D => 46,  // M
        // Named keys.
        0x20 => 49,  // space
        0x09 => 48,  // tab
        0x0D => 36,  // return
        0x1B => 53,  // escape
        0x08 => 51,  // backspace
        0x2E => 117, // forward delete
        0x24 => 115, // home
        0x23 => 119, // end
        0x21 => 116, // page up
        0x22 => 121, // page down
        0x25 => 123, // left
        0x27 => 124, // right
        0x28 => 125, // down
        0x26 => 126, // up
        0x70..=0x7B => {
            const FUNCTION_KEYS: [u16; 12] =
                [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
            FUNCTION_KEYS[(vk - 0x70) as usize]
        }
        _ => return None,
    };
    Some(code)
}

fn modifiers_for(hk: &Hotkey) -> u64 {
    let mut flags = 0;
    if hk.shift {
        flags |= CG_FLAG_SHIFT;
    }
    if hk.ctrl {
        flags |= CG_FLAG_CONTROL;
    }
    if hk.alt {
        flags |= CG_FLAG_ALTERNATE;
    }
    if hk.win {
        flags |= CG_FLAG_COMMAND;
    }
    flags
}

/// Type the text into whatever has focus, as unicode key events, so the keyboard layout does
/// not have to be able to produce the characters.
pub fn type_text(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
        if down.is_null() {
            return false;
        }
        let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
        if up.is_null() {
            CFRelease(down);
            return false;
        }
        CGEventKeyboardSetUnicodeString(down, units.len(), units.as_ptr());
        CGEventKeyboardSetUnicodeString(up, units.len(), units.as_ptr());
        CGEventPost(CG_SESSION_EVENT_TAP, down);
        CGEventPost(CG_SESSION_EVENT_TAP, up);
        CFRelease(down);
        CFRelease(up);
    }
    true
}

/// Is the frontmost application this one?
pub fn foreground_is_ours() -> bool {
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return false;
        }
        let attribute = CFStringCreateWithCString(
            std::ptr::null(),
            c"AXFocusedApplication".as_ptr(),
            CF_STRING_ENCODING_UTF8,
        );
        if attribute.is_null() {
            CFRelease(system);
            return false;
        }
        let mut focused: CFTypeRef = std::ptr::null();
        let status = AXUIElementCopyAttributeValue(system, attribute, &mut focused);
        CFRelease(attribute);
        CFRelease(system);
        if status != 0 || focused.is_null() {
            return false;
        }
        let mut pid: i32 = 0;
        let got = AXUIElementGetPid(focused, &mut pid);
        CFRelease(focused);
        got == 0 && pid as u32 == std::process::id()
    }
}

/// The hotkey, taken with an event tap so the chord can be swallowed instead of reaching
/// whatever has focus.
pub struct Thread {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

static HOTKEY_KEYCODE: Mutex<Option<u16>> = Mutex::new(None);
static HOTKEY_FLAGS: Mutex<Option<u64>> = Mutex::new(None);
static HOTKEY_HOLD: AtomicBool = AtomicBool::new(false);
static ON_PRESS: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);
static ON_RELEASE: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

extern "C" fn on_event(
    _proxy: CGEventTapProxy,
    kind: u64,
    event: CGEventRef,
    _info: *mut c_void,
) -> CGEventRef {
    unsafe {
        let keycode = CGEventGetIntegerValueField(event, CG_KEYBOARD_EVENT_KEYCODE) as u16;
        let wanted = match HOTKEY_KEYCODE.lock() {
            Ok(slot) => *slot,
            Err(_) => None,
        };
        let flags = match HOTKEY_FLAGS.lock() {
            Ok(slot) => *slot,
            Err(_) => None,
        };
        let (Some(wanted), Some(flags)) = (wanted, flags) else {
            return event;
        };
        let held = CGEventGetFlags(event)
            & (CG_FLAG_SHIFT | CG_FLAG_CONTROL | CG_FLAG_ALTERNATE | CG_FLAG_COMMAND)
            == flags;
        if keycode != wanted || !held {
            return event;
        }
        if kind == CG_KEY_DOWN {
            if let Ok(action) = ON_PRESS.lock() {
                if let Some(action) = action.as_ref() {
                    action();
                }
            }
            if HOTKEY_HOLD.load(Ordering::Relaxed) {
                return event;
            }
            return std::ptr::null();
        }
        if kind == CG_KEY_UP && HOTKEY_HOLD.load(Ordering::Relaxed) {
            if let Ok(action) = ON_RELEASE.lock() {
                if let Some(action) = action.as_ref() {
                    action();
                }
            }
            return std::ptr::null();
        }
        event
    }
}

impl Thread {
    pub fn start(
        hk: Hotkey,
        mode: Mode,
        on_press: impl Fn() + Send + 'static,
        on_release: impl Fn() + Send + 'static,
    ) -> Result<Thread, String> {
        if !trusted() {
            return Err(
                "macOS needs this app allowed under Privacy and Security, Accessibility, before \
                 it can take a hotkey"
                    .to_string(),
            );
        }
        let keycode = keycode_for_vk(hk.vk)
            .ok_or_else(|| format!("'{hk}' cannot be used as a hotkey on this system"))?;
        let stuck = || "the hotkey state is stuck".to_string();
        *HOTKEY_KEYCODE.lock().map_err(|_| stuck())? = Some(keycode);
        *HOTKEY_FLAGS.lock().map_err(|_| stuck())? = Some(modifiers_for(&hk));
        HOTKEY_HOLD.store(mode == Mode::Hold, Ordering::Relaxed);
        *ON_PRESS.lock().map_err(|_| stuck())? = Some(Box::new(on_press));
        *ON_RELEASE.lock().map_err(|_| stuck())? = Some(Box::new(on_release));

        let stop = Arc::new(AtomicBool::new(false));
        let join = std::thread::Builder::new()
            .name("hotkey".to_string())
            .spawn(move || unsafe {
                let mask = (1u64 << CG_KEY_DOWN) | (1u64 << CG_KEY_UP);
                let tap = CGEventTapCreate(
                    CG_SESSION_EVENT_TAP,
                    CG_HEAD_INSERT_EVENT_TAP,
                    CG_EVENT_TAP_OPTION_DEFAULT,
                    mask,
                    on_event,
                    std::ptr::null_mut(),
                );
                if tap.is_null() {
                    tinyasr_dictate_core::config::log(
                        "the hotkey could not be taken: macOS refused the event tap",
                    );
                    return;
                }
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
                if source.is_null() {
                    CFRelease(tap);
                    return;
                }
                let run_loop = CFRunLoopGetCurrent();
                CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);
                CFRunLoopRun();
                CFRelease(source);
                CFRelease(tap);
            })
            .map_err(|e| format!("the hotkey thread could not start: {e}"))?;

        Ok(Thread {
            stop,
            join: Some(join),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut keycode) = HOTKEY_KEYCODE.lock() {
            *keycode = None;
        }
        if let Ok(mut flags) = HOTKEY_FLAGS.lock() {
            *flags = None;
        }
        if let Some(join) = self.join.take() {
            let _ = join;
        }
    }
}
