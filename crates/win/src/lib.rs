//! Everything Boncuk asks of Windows. The modules have the names and the functions of
//! the Mac crate, so the app above them is the same.

// "chunks_exact" says the same and works with older compilers.
#![allow(clippy::chunks_exact_to_as_chunks)]

macro_rules! on_windows {
    ($($(#[$meta:meta])* $see:vis mod $name:ident;)*) => { $($(#[$meta])* #[cfg(windows)] $see mod $name;)* };
}

on_windows! {
    pub mod bead;
    pub mod captions;
    pub mod capture;
    pub mod clipboard;
    pub mod drag;
    pub mod host;
    pub mod media;
    pub mod menu;
    pub mod overlay;
    pub mod paste;
    pub mod picker;
    pub mod picture;
    pub mod playback;
    pub mod render;
    pub mod shrink;
    pub mod system;
    pub mod view;
    pub mod watch;
    mod camera;
    mod gpu;
    mod text;
    mod win;
}
/// The drawings need nothing of Windows, so they can be tried anywhere.
pub mod paint;

pub use boncuk_core::{Result, microphone, voice};
