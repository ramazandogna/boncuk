//! Everything the person can choose, saved as one small file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

macro_rules! choices {
    ($(#[$meta:meta])* $name:ident { $first:ident $(, $other:ident)* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { #[default] $first $(, $other)* }
    };
}

choices!(
    /** `System` follows the Mac's language. */
    Language { System, Tr, En, De, Es, Fr, Pt, Ru, Ar, Hi, Zh, Ja, Ko }
);
choices!(Place { Notch, Left, Right });
choices!(BeadSize { Normal, Small, Large });
choices!(Sounds { Quiet, Off, Normal });
choices!(Quality { High, Best, Balanced });
choices!(
    /** The shorter side of a recording, at most. `Full` keeps every pixel of the display. */
    Resolution { Full, P1440, P1080, P720 }
);
choices!(Noise { Medium, Off, Light, Strong, VeryStrong });
choices!(Loudness { Youtube, Narration, Untouched });
choices!(CaptionLanguage { Tr, En, Ja });
choices!(Shape { Circle, Square, Portrait, Wide });
choices!(Area { Display, Window, Region });

impl Resolution {
    /// The size of the video for a source of this size. It never grows.
    pub fn fit(self, width: f64, height: f64) -> (f64, f64) {
        let most = match self {
            Self::Full => return (width, height),
            Self::P1440 => 1440.0,
            Self::P1080 => 1080.0,
            Self::P720 => 720.0,
        };
        let k = (most / width.min(height)).min(1.0);
        (width * k, height * k)
    }
}

/// How long a recording is kept before it goes to the Trash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct KeepHours(u32);

impl KeepHours {
    pub const ALWAYS: Self = Self(0);
    pub const CHOICES: [u32; 9] = [0, 2, 5, 8, 12, 16, 24, 48, 168];

    pub fn seconds(self) -> Option<u64> {
        (self.0 != 0).then_some(self.0 as u64 * 3600)
    }
}

impl Default for KeepHours {
    fn default() -> Self {
        Self(168)
    }
}

impl TryFrom<u32> for KeepHours {
    type Error = String;
    fn try_from(hours: u32) -> Result<Self, String> {
        if Self::CHOICES.contains(&hours) { Ok(Self(hours)) } else { Err(format!("{hours} hours is not a choice")) }
    }
}

impl From<KeepHours> for u32 {
    fn from(keep: KeepHours) -> u32 {
        keep.0
    }
}

/// Where a camera or picture window was left: centre and width as fractions of the display.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub width: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    pub place: Place,
    pub bead_size: BeadSize,
    /// The bead waits as an icon in the menu bar.
    pub tucked: bool,
    pub follow_pointer: bool,
    pub breeze: bool,
    pub keep_hours: KeepHours,
    pub sounds: Sounds,
    /// The system hears of it when the first start is done.
    pub open_at_login: bool,

    pub quality: Quality,
    pub resolution: Resolution,
    pub frame_rate: u32,
    pub grid: bool,
    pub show_cursor: bool,
    /// Seconds that the bead counts down before any recording.
    pub countdown: u32,

    /// `None` follows the Mac's own choice of microphone.
    pub microphone: Option<String>,
    pub noise: Noise,
    pub loudness: Loudness,
    pub soften_plosives: bool,

    pub digit_seek: bool,
    pub start_speed: f64,
    pub caption_language: CaptionLanguage,

    /// A new version is installed without asking. When this is off, the panel offers it.
    pub auto_update: bool,
    pub announcements: bool,
    /// The person was asked whether sound and video should always open here.
    pub default_asked: bool,
    /// The same for pictures.
    pub pictures_asked: bool,
    pub open_shortcut: String,
    pub record_shortcut: String,
    pub keys: Keys,

    /// Where recordings go. `None` is the folder in Documents.
    pub voice_folder: Option<PathBuf>,
    pub screen_folder: Option<PathBuf>,
    /// Asks for a place after every recording.
    pub ask_where: bool,
    /// Other folders that people chose, so that the library finds what is in them.
    pub places: Vec<PathBuf>,
    /// macOS has been asked for the Documents folder, and for the screen.
    pub documents_asked: bool,
    pub screen_asked: bool,
    /// macOS has shown its question about pressing ⌘V for the person.
    pub paste_asked: bool,
    /// The same for the folder where macOS keeps pictures of the screen.
    pub shots_asked: bool,

    /// Keeps what is copied. Off until the person wants it.
    pub clipboard: bool,
    pub clip_limit: u32,
    pub clipboard_shortcut: String,
    /// Its first shortcut was another one. Who still had that has got the new one.
    pub clipboard_moved: bool,

    pub story_seen: bool,
    /// The page with the choices about updates and counting was shown.
    pub setup_seen: bool,
    /// The page with every permission was shown. An older Boncuk asked for fewer.
    pub permits_seen: bool,

    /// Switches of the panel, remembered between recordings.
    pub use_microphone: bool,
    pub use_mac_sound: bool,
    pub use_camera: bool,
    pub use_picture: bool,
    pub area: Area,
    pub shape: Shape,
    pub camera_spot: Option<Spot>,
    pub picture_spot: Option<Spot>,
    pub picture: Option<String>,

    /// Seconds since 1970 of the last daily check.
    pub last_check: u64,
    /// The version that ran last. When it is another one, Boncuk was updated.
    pub last_version: String,
    pub last_announcement: String,
    /// The announcement that was read or put away in the panel.
    pub seen_announcement: String,
    /// Seconds since 1970 of the last time this copy was counted.
    pub last_count: u64,
}

/// The keys of the panel that people can change, as the pages write them: `⌘+r`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Keys {
    pub record: String,
    pub pause: String,
    pub back: String,
    pub listen: String,
    pub undo: String,
    pub microphone: String,
    pub mac_sound: String,
    pub camera: String,
    pub picture: String,
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            record: "⌘+r".into(),
            pause: "⌘+p".into(),
            back: "⌘+j".into(),
            listen: " ".into(),
            undo: "⌘+z".into(),
            microphone: "⌘+m".into(),
            mac_sound: "⌘+s".into(),
            camera: "⌘+k".into(),
            picture: "⌘+g".into(),
        }
    }
}

impl Keys {
    /// Quit, close, copy, select all, settings and the tabs keep their keys.
    const TAKEN: &str = "qwca,1234";

    /// Every key does one thing. Without ⌘ only Space is free: letters are for typing.
    fn check(&self) -> Result<(), String> {
        let all = [
            &self.record,
            &self.pause,
            &self.back,
            &self.listen,
            &self.undo,
            &self.microphone,
            &self.mac_sound,
            &self.camera,
            &self.picture,
        ];
        for (i, key) in all.iter().enumerate() {
            let letter = key.strip_prefix("⌘+").unwrap_or_default();
            let mut letters = letter.chars();
            let one = letters.next().is_some_and(|c| !c.is_whitespace() && !c.is_control() && !Self::TAKEN.contains(c));
            if key.as_str() != " " && !(one && letters.next().is_none() && letter == letter.to_lowercase()) {
                return Err(format!("{key} cannot be used"));
            }
            if all[..i].contains(key) {
                return Err(format!("{key} is used twice"));
            }
        }
        Ok(())
    }
}

/// On Windows it stays: Ctrl+Shift+V pastes there in a terminal.
const OLD_CLIPBOARD: &str = "ctrl+alt+KeyV";

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            place: Place::default(),
            bead_size: BeadSize::default(),
            tucked: false,
            follow_pointer: true,
            breeze: true,
            keep_hours: KeepHours::default(),
            sounds: Sounds::default(),
            open_at_login: true,
            quality: Quality::default(),
            resolution: Resolution::default(),
            frame_rate: 60,
            grid: true,
            show_cursor: true,
            countdown: 3,
            microphone: None,
            noise: Noise::default(),
            loudness: Loudness::default(),
            soften_plosives: true,
            digit_seek: true,
            start_speed: 1.0,
            caption_language: CaptionLanguage::default(),
            auto_update: true,
            announcements: true,
            default_asked: false,
            pictures_asked: false,
            open_shortcut: "ctrl+alt+KeyB".into(),
            record_shortcut: "ctrl+alt+KeyR".into(),
            keys: Keys::default(),
            voice_folder: None,
            screen_folder: None,
            ask_where: true,
            places: Vec::new(),
            documents_asked: false,
            screen_asked: false,
            paste_asked: false,
            shots_asked: false,
            clipboard: false,
            clip_limit: 50,
            clipboard_shortcut: if cfg!(windows) { OLD_CLIPBOARD } else { "shift+super+KeyV" }.into(),
            clipboard_moved: true,
            story_seen: false,
            setup_seen: false,
            permits_seen: false,
            use_microphone: true,
            use_mac_sound: false,
            use_camera: false,
            use_picture: false,
            area: Area::default(),
            shape: Shape::default(),
            camera_spot: None,
            picture_spot: None,
            picture: None,
            last_check: 0,
            last_version: String::new(),
            last_announcement: String::new(),
            seen_announcement: String::new(),
            last_count: 0,
        }
    }
}

impl Settings {
    /// Reads the file. One value that this version does not know falls back to its
    /// default and leaves the others alone.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else { return Self::default() };
        let Ok(serde_json::Value::Object(saved)) = serde_json::from_str(&text) else { return Self::default() };
        let mut settings = Self::default();
        let moved = saved.contains_key("clipboardMoved");
        for (key, value) in saved {
            if key == "clipboardShortcut" && value == OLD_CLIPBOARD && !moved {
                continue;
            }
            if let Ok(next) = settings.with(&key, value) {
                settings = next;
            }
        }
        settings
    }

    /// A copy with one value changed, checked by its type.
    pub fn with(&self, key: &str, value: serde_json::Value) -> Result<Self, String> {
        let serde_json::Value::Object(mut all) = serde_json::to_value(self).map_err(|e| e.to_string())? else {
            unreachable!("settings are an object")
        };
        match all.get_mut(key) {
            Some(slot) => *slot = value,
            None => return Err(format!("no setting called {key}")),
        }
        let next: Self = serde_json::from_value(all.into()).map_err(|e| e.to_string())?;
        if ![30, 60, 120].contains(&next.frame_rate)
            || ![0, 3, 5].contains(&next.countdown)
            || ![25, 50, 100, 200].contains(&next.clip_limit)
            || !(0.5..=2.0).contains(&next.start_speed)
        {
            return Err(format!("{key} is out of range"));
        }
        next.keys.check()?;
        Ok(next)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomically(path, &serde_json::to_vec_pretty(self)?)
    }
}

/// Writes beside the file and renames, so a crash leaves the old or the new one.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension("draft");
    let mut file = fs::File::create(&draft)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&draft, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_first_keys_of_the_clipboard_are_replaced() {
        let file = std::env::temp_dir().join(format!("boncuk-keys-{}.json", std::process::id()));
        let load = |saved: serde_json::Value| {
            fs::write(&file, saved.to_string()).unwrap();
            Settings::load(&file).clipboard_shortcut
        };
        let usual = Settings::default().clipboard_shortcut;
        assert_eq!(load(json!({ "clipboardShortcut": OLD_CLIPBOARD })), usual);
        assert_eq!(load(json!({ "clipboardShortcut": "ctrl+KeyJ" })), "ctrl+KeyJ");
        // Chosen again by hand, after the change.
        assert_eq!(load(json!({ "clipboardShortcut": OLD_CLIPBOARD, "clipboardMoved": true })), OLD_CLIPBOARD);
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn survives_a_round_trip_and_unknown_values() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep/settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        let changed = Settings::default().with("keepHours", json!(24)).unwrap().with("noise", json!("strong")).unwrap();
        changed.save(&path).unwrap();
        assert_eq!(Settings::load(&path), changed);

        fs::write(&path, r#"{"noise":"from the future","grid":false,"gone":1}"#).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!((loaded.noise, loaded.grid), (Noise::Medium, false));
        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn a_smaller_resolution_keeps_the_shape_and_never_grows() {
        assert_eq!(Resolution::P1080.fit(3840.0, 2160.0), (1920.0, 1080.0));
        assert_eq!(Resolution::P720.fit(1000.0, 2000.0), (720.0, 1440.0));
        assert_eq!(Resolution::P1440.fit(640.0, 480.0), (640.0, 480.0));
        assert_eq!(Resolution::Full.fit(3456.0, 2234.0), (3456.0, 2234.0));
        assert!(Settings::default().with("resolution", json!("p1080")).is_ok_and(|s| s.resolution == Resolution::P1080));
    }

    #[test]
    fn refuses_what_is_not_a_choice() {
        let s = Settings::default();
        assert!(s.with("keepHours", json!(3)).is_err());
        assert!(s.with("frameRate", json!(240)).is_err());
        assert!(s.with("countdown", json!(9)).is_err());
        assert!(s.with("keys", json!({"back": "⌘+b"})).is_ok_and(|s| s.keys.back == "⌘+b" && s.keys.record == "⌘+r"));
        for wrong in ["⌘+r", "⌘+q", "⌘+", "⌘+rr", "b", "⌘+B", ""] {
            assert!(s.with("keys", json!({"back": wrong})).is_err(), "{wrong}");
        }
        assert!(s.with("nothing", json!(1)).is_err());
        assert_eq!(KeepHours::ALWAYS.seconds(), None);
    }
}
