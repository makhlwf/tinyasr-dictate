//! Everything a dictation app needs that is not a window.
//!
//! The recogniser, the model catalogue and its downloads, the settings, the audio file
//! decoding, the resampling, and the OpenAI-compatible server. Nothing here knows about
//! wxWidgets, Win32 or any other window system: the pieces it cannot own by itself (a
//! microphone, the keyboard, the clipboard, a tone) are traits in [`platform`], and each
//! front-end implements them.
//!
//! This crate is also where the CI caches get their workout: it depends on the engine, the audio
//! decoders and the HTTP client, so a change here rebuilds every one of them.

pub mod audio;
pub mod audiofile;
pub mod catalog;
pub mod config;
pub mod engine;
pub mod http;
pub mod models;
pub mod platform;
pub mod server;
pub mod wav;
