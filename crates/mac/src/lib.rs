//! Everything Boncuk asks of macOS.

pub mod bead;
pub mod captions;
pub mod capture;
pub mod clipboard;
pub mod drag;
pub mod host;
pub mod media;
pub mod menu;
mod notes;
pub mod overlay;
pub mod paste;
pub mod picker;
pub mod picture;
pub mod playback;
pub mod render;
pub mod screenshots;
pub mod shrink;
pub mod system;
pub mod view;
pub mod watch;

mod ffi;

pub use boncuk_core::{microphone, voice};

pub use boncuk_core::Result;
