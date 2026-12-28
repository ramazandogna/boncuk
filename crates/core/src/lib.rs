//! What Boncuk does, without any code for one system.

pub mod audio;
pub mod choice;
pub mod clips;
pub mod library;
pub mod microphone;
pub mod news;
pub mod phase;
pub mod placement;
pub mod queue;
pub mod session;
pub mod settings;
pub mod ssim;
pub mod sway;
pub mod take;
pub mod timeline;
pub mod voice;
pub mod wav;
pub mod words;

pub type Result<T> = std::result::Result<T, String>;
