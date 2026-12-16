//! Diagnostics for the tray icon bug.
//!
//! The app was closing when the Applications key was pressed on the tray icon. The log this
//! module writes found the cause: the tray menu was freed while the icon still pointed at it.
//! The log stays, because it is what settled it: every message that reaches the windows, and a
//! file if the process ever dies of an exception.
//!
//! Everything lands in `%LOCALAPPDATA%\tinyasr-dictate\`:
//! - `messages.log`: window messages, one line each, flushed as they arrive.
//! - `crash.txt`: written by the panic hook or by the unhandled exception filter, with the
//!   exception code and the address it happened at.

use std::cell::RefCell;
use std::io::Write;

thread_local! {
    /// The frame's handle, so its messages can be told apart from the icon's.
    static FRAME_HANDLE: RefCell<isize> = const { RefCell::new(0) };
}

/// Where the diagnostics go.
pub fn directory() -> std::path::PathBuf {
    tinyasr_dictate_core::config::data_dir()
}

/// The log stops growing at this size so a diagnostic build cannot fill the disk.
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;

fn append(file: &str, line: &str) {
    let dir = directory();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(file);
    if file == "messages.log" {
        let too_big = std::fs::metadata(&path)
            .map(|meta| meta.len() > MAX_LOG_BYTES)
            .unwrap_or(false);
        if too_big {
            return;
        }
    }
    if let Ok(mut handle) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(file))
    {
        let _ = writeln!(handle, "{line}");
        let _ = handle.flush();
    }
}

/// Say what happened, in the message log and in the ordinary app log.
pub fn note(text: &str) {
    append("messages.log", &format!("note: {text}"));
    tinyasr_dictate_core::config::log(text);
}

/// A crash file, so a process that dies leaves something behind.
fn write_crash(what: &str, detail: &str) {
    append(
        "crash.txt",
        &format!(
            "{} {what}\n{detail}\n",
            tinyasr_dictate_core::config::stamp()
        ),
    );
}

/// Catch panics and unhandled exceptions. Call once, before any window exists.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let where_at = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown place".to_string());
        write_crash(
            "panic",
            &format!("{where_at}\n{}", info.payload_as_str().unwrap_or("(no text)")),
        );
        previous(info);
    }));

    #[cfg(windows)]
    unsafe {
        windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(
            unhandled_exception,
        ));
    }
}

#[cfg(windows)]
unsafe extern "system" fn unhandled_exception(
    info: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    let mut detail = String::from("no details");
    if !info.is_null() {
        let pointers = &*info;
        if !pointers.ExceptionRecord.is_null() {
            let record = &*pointers.ExceptionRecord;
            detail = format!(
                "code {:#010x} at address {:#018x}",
                record.ExceptionCode.0 as u32, record.ExceptionAddress as usize
            );
        }
    }
    write_crash("unhandled exception", &detail);
    // Let Windows do whatever it would have done: this only records.
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(windows)]
mod watch {
    use super::{append, note, FRAME_HANDLE};
    use std::ffi::c_void;
    use std::sync::Mutex;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::core::BOOL;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, EnumWindows, GetClassNameW, GetWindowThreadProcessId,
        IsWindowVisible, RegisterWindowMessageW, SetWindowLongPtrW, GWLP_WNDPROC, WM_CLOSE,
        WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
        WM_LBUTTONUP, WM_MENUCOMMAND, WM_MENUSELECT, WM_NCDESTROY, WM_QUIT, WM_RBUTTONUP,
        WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    static ORIGINALS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

    fn class_of(hwnd: HWND) -> String {
        let mut buffer = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buffer) };
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
    }

    fn title_of(hwnd: HWND) -> String {
        // Asking a window for its title re-enters this same window proc, because Windows
        // answers WM_GETTEXT by calling it. The nested question gets no answer instead of
        // recursing down the stack.
        thread_local! {
            static ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if ASKING.with(|asking| asking.replace(true)) {
            return String::new();
        }
        let mut buffer = [0u16; 256];
        let len = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer)
        };
        ASKING.with(|asking| asking.set(false));
        String::from_utf16_lossy(&buffer[..len.max(0) as usize])
    }

    /// The notification area's callback to a wxWidgets tray icon. wxWidgets registers this
    /// name, so registering the same name here gives us the same number for this session and
    /// the log can name what the shell asked for.
    fn icon_message() -> u32 {
        static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        *ID.get_or_init(|| unsafe {
            RegisterWindowMessageW(windows::core::w!("wxTaskBarIconMessage"))
        })
    }

    fn icon_event(lparam: isize) -> &'static str {
        match lparam as u32 {
            0x0200 => "mouse moved",
            0x0201 => "left button down",
            0x0202 => "left button up",
            0x0203 => "left double click",
            0x0204 => "right button down",
            0x0205 => "right button up",
            0x0206 => "right double click",
            _ => "another icon event",
        }
    }

    fn name_of(message: u32) -> &'static str {
        match message {
            WM_CLOSE => "WM_CLOSE",
            WM_DESTROY => "WM_DESTROY",
            WM_NCDESTROY => "WM_NCDESTROY",
            WM_QUIT => "WM_QUIT",
            WM_COMMAND => "WM_COMMAND",
            WM_SYSCOMMAND => "WM_SYSCOMMAND",
            WM_CONTEXTMENU => "WM_CONTEXTMENU",
            WM_RBUTTONUP => "WM_RBUTTONUP",
            WM_LBUTTONUP => "WM_LBUTTONUP",
            WM_KEYDOWN => "WM_KEYDOWN",
            WM_KEYUP => "WM_KEYUP",
            WM_SYSKEYDOWN => "WM_SYSKEYDOWN",
            WM_SYSKEYUP => "WM_SYSKEYUP",
            WM_HOTKEY => "WM_HOTKEY",
            WM_MENUSELECT => "WM_MENUSELECT",
            WM_MENUCOMMAND => "WM_MENUCOMMAND",
            WM_ENDSESSION => "WM_ENDSESSION",
            _ => "",
        }
    }

    /// The frame gets a short list, because it sees thousands of messages a second. The
    /// icon's window gets everything: it is idle until the keyboard touches it.
    /// Messages Windows sends in endless streams: paint, cursor and mouse movement. Logging
    /// them would turn the log into gigabytes of noise and bury the ones that matter.
    fn noise(message: u32) -> bool {
        matches!(
            message,
            0x000D // WM_GETTEXT
            | 0x000E // WM_GETTEXTLENGTH
            | 0x000F // WM_PAINT
            | 0x0014 // WM_ERASEBKGND
            | 0x0020 // WM_SETCURSOR
            | 0x0024 // WM_GETMINMAXINFO
            | 0x0084 // WM_NCHITTEST
            | 0x0113 // WM_TIMER
            | 0x0121 // WM_ENTERIDLE
            | 0x0200 // WM_MOUSEMOVE
            | 0x00A0 // WM_NCMOUSEMOVE
            | 0x02A2 // WM_NCMOUSELEAVE
            | 0x02A3 // WM_MOUSELEAVE
            | 0x0318 // WM_SYSTIMER
        )
    }

    fn worth_logging(is_frame: bool, message: u32) -> bool {
        if noise(message) {
            return false;
        }
        if !is_frame {
            return true;
        }
        !name_of(message).is_empty()
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let frame = FRAME_HANDLE.with(|handle| *handle.borrow());
        let is_frame = frame == hwnd.0 as isize;
        if worth_logging(is_frame, message) {
            let name = name_of(message);
            append(
                "messages.log",
                &format!(
                    "{} hwnd={:#x} class={} title=\"{}\" msg={} ({}) wparam={:#x} lparam={:#x}",
                    tinyasr_dictate_core::config::stamp(),
                    hwnd.0 as isize,
                    class_of(hwnd),
                    title_of(hwnd),
                    message,
                    if name.is_empty() { "other" } else { name },
                    wparam.0,
                    lparam.0
                ),
            );
        }

        // The notification area's own callback: this is what the Applications key and a
        // right-click on the icon produce. It is recorded and passed on to wxWidgets, which
        // answers it by opening the tray menu.
        if message == icon_message() {
            note(&format!(
                "the shell asked the tray icon for {} ({}), window {:#x}",
                icon_event(lparam.0),
                lparam.0,
                hwnd.0 as isize
            ));
        }

        let original = ORIGINALS
            .lock()
            .ok()
            .and_then(|pairs| {
                pairs
                    .iter()
                    .find(|(window, _)| *window == hwnd.0 as isize)
                    .map(|(_, proc)| *proc)
            });
        match original {
            Some(original) if original != 0 => {
                let proc: WNDPROC = std::mem::transmute(original);
                CallWindowProcW(Some(proc), hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }

    type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

    unsafe extern "system" fn collect(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner != GetCurrentProcessId() {
            return true.into();
        }
        let class = class_of(hwnd);
        let visible = IsWindowVisible(hwnd).as_bool();
        append(
            "messages.log",
            &format!(
                "{} found window {:#x} class={} title=\"{}\" visible={}",
                tinyasr_dictate_core::config::stamp(),
                hwnd.0 as isize,
                class,
                title_of(hwnd),
                visible
            ),
        );
        let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, window_proc as usize as isize);
        if previous != 0 {
            if let Ok(mut pairs) = ORIGINALS.lock() {
                pairs.push((hwnd.0 as isize, previous));
            }
        }
        true.into()
    }

    /// Watch every window this process owns. Call once the frame and the icon exist.
    pub fn windows_of_this_process(frame: isize) {
        FRAME_HANDLE.with(|handle| *handle.borrow_mut() = frame);
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(0));
        }
        note("watching the windows for messages");
    }

    #[allow(dead_code)]
    fn unused(_: *mut c_void) {}
}

#[cfg(windows)]
pub use watch::windows_of_this_process;

#[cfg(not(windows))]
pub fn windows_of_this_process(_frame: isize) {}
