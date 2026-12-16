//! The desktop front-end's side of the engine's platform traits.
//!
//! The engine asks for a tone, the keyboard, the clipboard and a microphone; this answers
//! with the desktop implementations. Windows uses Win32 directly. macOS and Linux have the
//! clipboard through wxWidgets, and their own hotkey and typing work is still to come, so
//! `type_text` and the hotkey say plainly that they are unavailable instead of pretending.

use std::sync::mpsc::Sender;
use std::sync::Arc;

use tinyasr_dictate_core::platform::{Capture, Platform, Tone};

/// The one platform the desktop builds use.
pub struct Desktop;

pub fn desktop() -> Arc<dyn Platform> {
    Arc::new(Desktop)
}

impl Platform for Desktop {
    fn tone(&self, tone: Tone) {
        crate::inject::tone(tone)
    }

    fn foreground_is_ours(&self) -> bool {
        crate::inject::foreground_is_ours()
    }

    fn type_text(&self, text: &str) -> bool {
        crate::inject::type_text(text)
    }

    fn copy_to_clipboard(&self, text: &str) -> bool {
        crate::inject::copy_to_clipboard(text)
    }

    fn start_capture(&self, sink: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, String> {
        crate::capture::start(sink)
    }
}
