//! What the engine needs from the machine it runs on, as traits.
//!
//! The desktop front-end implements these with Win32, wxWidgets or whatever the platform
//! offers; a phone app implements them with its own audio and text APIs. The engine only
//! ever sees this surface, so it compiles and runs anywhere.

use std::sync::mpsc::Sender;

/// A short tone, so a blind user hears what happened without a screen reader having to
/// say anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Start,
    Stop,
    Error,
}

/// An open microphone. Dropping it stops the recording. Not `Send`: a platform's audio
/// stream is not necessarily safe to move between threads, and it never has to be, because
/// the engine opens it, uses it and drops it on its own thread.
pub trait Capture {}

/// The machine, as the engine needs it.
pub trait Platform: Send + Sync {
    /// Play a short tone, if the user has sounds on.
    fn tone(&self, tone: Tone);

    /// Is our own window the one with focus? Typing into ourselves is pointless.
    fn foreground_is_ours(&self) -> bool;

    /// Type text into the focused window. False when the system refuses or the platform
    /// cannot do it, so the caller can fall back to the clipboard instead of pretending.
    fn type_text(&self, text: &str) -> bool;

    /// Put text on the clipboard.
    fn copy_to_clipboard(&self, text: &str) -> bool;

    /// Open the microphone, handing 100 ms blocks of 16 kHz mono samples to `sink`.
    fn start_capture(&self, sink: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, String>;

    /// Whether this device starts dictation with a hotkey. A phone does not, and telling a phone
    /// user to press one describes a device they are not holding.
    fn has_hotkey(&self) -> bool {
        true
    }
}
