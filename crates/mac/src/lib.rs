//! Everything Boncuk asks of macOS.

pub mod bead;
pub mod captions;
pub mod capture;
pub mod clipboard;
pub mod drag;
pub mod host;
pub mod media;
pub mod menu;
pub mod microphone;
pub mod overlay;
pub mod picker;
pub mod picture;
pub mod playback;
pub mod render;
pub mod session;
pub mod shrink;
pub mod system;
pub mod view;
pub mod voice;
pub mod watch;

mod ffi;

pub type Result<T> = std::result::Result<T, String>;
