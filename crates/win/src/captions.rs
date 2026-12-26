//! Captions need a model for speech. macOS brings one that works without the network,
//! Windows does not, so there are none here yet.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn available() -> bool {
    false
}

pub fn make(_path: &Path, _locale: &str) -> Result<Vec<Line>> {
    Err("captions are not available on Windows yet".into())
}
