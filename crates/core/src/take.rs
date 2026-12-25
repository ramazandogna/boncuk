//! A voice take is a list of parts that point into raw recordings.
//!
//! Every edit builds a new list, so the raw files stay as they were and undo is
//! only a step back to the previous list. Times are in microseconds because raw
//! files may have different sample rates.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// Waveform bars for each second of sound.
pub const BARS_PER_SECOND: u64 = 12;
pub const SECOND: u64 = 1_000_000;

/// The time at which a waveform bar starts.
pub fn bar_time(bar: u64) -> u64 {
    bar * SECOND / BARS_PER_SECOND
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// Name of the raw file, inside the folder of the take.
    pub file: String,
    pub start: u64,
    pub length: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Take {
    parts: Vec<Part>,
    history: Vec<Vec<Part>>,
}

impl Take {
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub fn length(&self) -> u64 {
        self.parts.iter().map(|p| p.length).sum()
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Replaces `range` with `new`. This one operation is every edit:
    /// continuing (an empty range at the end), recording over (as long as the new
    /// part), saying again (the selection) and throwing away (nothing new).
    pub fn replace(&mut self, range: Range<u64>, new: Option<Part>) {
        let length = self.length();
        let (from, to) = (range.start.min(length), range.end.clamp(range.start, length.max(range.start)).min(length));
        let mut parts = Vec::with_capacity(self.parts.len() + 2);
        parts.extend(slice(&self.parts, 0..from));
        parts.extend(new.filter(|p| p.length > 0));
        parts.extend(slice(&self.parts, to..length));
        self.history.push(std::mem::replace(&mut self.parts, parts));
    }

    pub fn undo(&mut self) -> bool {
        let Some(parts) = self.history.pop() else { return false };
        self.parts = parts;
        true
    }

    /// The raw file and the time in it that is heard at `time`.
    pub fn locate(&self, time: u64) -> Option<(&str, u64)> {
        let mut start = 0;
        for part in &self.parts {
            if time < start + part.length {
                return Some((&part.file, part.start + time - start));
            }
            start += part.length;
        }
        None
    }

    /// Every raw file that this take, or an undo, still needs.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.history.iter().flatten().chain(&self.parts).map(|p| p.file.as_str())
    }
}

fn slice(parts: &[Part], range: Range<u64>) -> Vec<Part> {
    let mut start = 0;
    let mut kept = Vec::new();
    for part in parts {
        let from = range.start.max(start);
        let to = range.end.min(start + part.length);
        if from < to {
            kept.push(Part { file: part.file.clone(), start: part.start + from - start, length: to - from });
        }
        start += part.length;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(file: &str, start: u64, length: u64) -> Part {
        Part { file: file.into(), start, length }
    }

    fn take() -> Take {
        let mut take = Take::default();
        take.replace(0..0, Some(part("a", 0, 100)));
        take
    }

    #[test]
    fn continuing_adds_to_the_end() {
        let mut t = take();
        t.replace(100..100, Some(part("b", 0, 50)));
        assert_eq!(t.parts(), [part("a", 0, 100), part("b", 0, 50)]);
        assert_eq!(t.length(), 150);
    }

    #[test]
    fn recording_over_replaces_as_much_as_was_said() {
        let mut t = take();
        t.replace(40..60, Some(part("b", 0, 20)));
        assert_eq!(t.parts(), [part("a", 0, 40), part("b", 0, 20), part("a", 60, 40)]);
        assert_eq!(t.length(), 100);
    }

    #[test]
    fn recording_over_may_run_past_the_end() {
        let mut t = take();
        t.replace(80..130, Some(part("b", 0, 50)));
        assert_eq!(t.length(), 130);
        assert_eq!(t.locate(129), Some(("b", 49)));
    }

    #[test]
    fn saying_again_may_change_the_length() {
        let mut t = take();
        t.replace(20..30, Some(part("b", 5, 70)));
        assert_eq!(t.length(), 160);
        assert_eq!(t.locate(20), Some(("b", 5)));
        assert_eq!(t.locate(90), Some(("a", 30)));
    }

    #[test]
    fn throwing_away_across_parts_and_undo() {
        let mut t = take();
        t.replace(100..100, Some(part("b", 0, 50)));
        let before = t.clone();
        t.replace(90..110, None);
        assert_eq!(t.parts(), [part("a", 0, 90), part("b", 10, 40)]);
        assert!(t.undo());
        assert_eq!(t, before);
        assert!(t.undo() && t.undo());
        assert_eq!(t.length(), 0);
        assert!(!t.undo());
    }

    #[test]
    fn a_range_outside_the_take_is_harmless() {
        let mut t = take();
        t.replace(500..900, None);
        assert_eq!(t.length(), 100);
        t.replace(0..u64::MAX, None);
        assert_eq!(t.length(), 0);
        assert_eq!(t.locate(0), None);
    }

    #[test]
    fn files_needed_by_undo_are_kept() {
        let mut t = take();
        t.replace(0..100, Some(part("b", 0, 10)));
        assert!(t.files().any(|f| f == "a"));
    }
}
