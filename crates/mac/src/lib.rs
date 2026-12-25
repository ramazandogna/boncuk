//! Everything Boncuk asks of macOS.

pub mod capture;
pub mod media;
pub mod microphone;
pub mod session;
pub mod voice;

mod ffi;

pub type Result<T> = std::result::Result<T, String>;
