//! Announcements: `announcements.json` in the repository, which the app reads once a day.
//!
//! Each one has its text under the name of the language, as version 0.1 expects it, and a
//! title. Anything that does not look right is left out, because the file comes from the
//! network.

use serde::Serialize;
use serde_json::Value;

/// What this version already knows, for when there is no network.
pub const BUILT_IN: &[u8] = include_bytes!("../../../announcements.json");
/// An announcement may open our own pages and nothing else.
const OURS: [&str; 2] = ["https://boncuk.ramazandogna.com", "https://github.com/ramazandogna/boncuk"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct News {
    pub id: String,
    /// Like `2026-12-27`.
    pub date: String,
    pub title: String,
    pub text: String,
    /// The page only needs to know whether there is one.
    #[serde(serialize_with = "is_there")]
    pub link: Option<String>,
}

fn is_there<S: serde::Serializer>(link: &Option<String>, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_bool(link.is_some())
}

/// The announcements in one language, or in English where that is missing.
pub fn read(file: &[u8], code: &str) -> Vec<News> {
    let Ok(Value::Array(all)) = serde_json::from_slice(file) else { return Vec::new() };
    let word = |value: &Value| value.as_str().map(str::to_string).filter(|t| !t.is_empty());
    let spoken = |of: &Value| word(&of[code]).or_else(|| word(&of["en"]));
    all.iter()
        .take(30)
        .filter_map(|one| {
            Some(News {
                id: word(&one["id"])?,
                date: word(&one["date"]).unwrap_or_default(),
                title: spoken(&one["title"]).unwrap_or_else(|| "Boncuk".into()),
                text: spoken(one)?,
                link: word(&one["link"]).filter(|link| is_ours(link)),
            })
        })
        .collect()
}

fn is_ours(link: &str) -> bool {
    // What follows must be a part of the address, not a longer name of a host.
    OURS.iter().any(|our| link.strip_prefix(our).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#'])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_announcement_speaks_every_language() {
        let all: Value = serde_json::from_slice(BUILT_IN).unwrap();
        for one in all.as_array().unwrap() {
            for code in ["tr", "en", "de", "es", "fr", "pt", "ru", "ar", "hi", "zh", "ja", "ko"] {
                assert!(one[code].is_string() && one["title"][code].is_string(), "{} in {code}", one["id"]);
            }
        }
        let read = read(BUILT_IN, "tr");
        assert_eq!(read.len(), all.as_array().unwrap().len());
        assert!(read.iter().all(|n| n.link.is_some() && n.date.len() == 10));
    }

    #[test]
    fn a_strange_file_does_no_harm() {
        assert_eq!(read(b"<html>", "en"), []);
        assert_eq!(read(br#"[{"id":"a"},{"text":1},7]"#, "en"), []);
        let odd = br#"[{"id":"a","en":"x","link":"https://boncuk.ramazandogna.com.evil.example/"}]"#;
        assert_eq!(read(odd, "de")[0].link, None);
        assert_eq!(read(br#"[{"id":"a","en":"x"}]"#, "de")[0].text, "x");
    }
}
