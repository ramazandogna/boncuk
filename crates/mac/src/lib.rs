//! Everything Boncuk asks of macOS.

pub mod captions;
pub mod capture;
pub mod media;
pub mod microphone;
pub mod picture;
pub mod session;
pub mod shrink;
pub mod system;
pub mod voice;

mod ffi;

pub type Result<T> = std::result::Result<T, String>;
