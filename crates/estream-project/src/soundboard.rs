//! The soundboard: pads that play a sound, show a visual effect over the canvas, or both.
//! Pages are shared by every setup (see [`shared`]) unless kept to one setup.

pub mod archive;
pub mod shared;

use crate::Chord;
use estream_core::{CanvasId, PadId, Rgba8};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Soundboard {
    /// Tabs of pads ("Memes", "Hype").
    pub pages: Vec<PadPage>,
    /// Stops every pad's sound and visual at once.
    pub stop_hotkey: Chord,
}

impl Soundboard {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.stop_hotkey.is_empty()
    }

    pub fn pads(&self) -> impl Iterator<Item = &Pad> {
        self.pages.iter().flat_map(|p| &p.pads)
    }

    pub fn find(&self, id: PadId) -> Option<&Pad> {
        self.pads().find(|p| p.id == id)
    }

    pub fn find_mut(&mut self, id: PadId) -> Option<&mut Pad> {
        self.pages
            .iter_mut()
            .flat_map(|p| &mut p.pads)
            .find(|p| p.id == id)
    }

    /// The pad called `name` (any case), or with this id.
    pub fn by_name(&self, name: &str) -> Option<&Pad> {
        let name = name.trim();
        self.pads()
            .find(|p| p.name.trim().eq_ignore_ascii_case(name))
            .or_else(|| self.pads().find(|p| p.id.to_string() == name))
    }

    /// The page holding pad `id` and the pad's index on it.
    pub fn position(&self, id: PadId) -> Option<(usize, usize)> {
        self.pages
            .iter()
            .enumerate()
            .find_map(|(i, page)| page.pads.iter().position(|p| p.id == id).map(|j| (i, j)))
    }

    /// Whether any pad plays into the stream (the board then needs its mixer source).
    pub fn reaches_stream(&self) -> bool {
        self.pads().any(|p| p.sound.is_some() && p.hear != Hear::Me)
    }

    /// Whether any pad shows a visual (the canvases then need the effects layer).
    pub fn has_visuals(&self) -> bool {
        self.pads().any(|p| p.visual.is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadPage {
    pub name: String,
    #[serde(default)]
    pub pads: Vec<Pad>,
    /// Kept with the setup it was made in; other pages are shared by every setup.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_only: bool,
}

impl PadPage {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            pads: Vec::new(),
            setup_only: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub id: PadId,
    pub name: String,
    /// An emoji or a short text shown on the pad ("": the name's first letter, or the visual's
    /// picture when it is an image).
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_color")]
    pub color: Rgba8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<PadSound>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual: Option<PadVisual>,
    #[serde(default)]
    pub hear: Hear,
    #[serde(default)]
    pub again: Again,
    #[serde(default, skip_serializing_if = "Chord::is_empty")]
    pub hotkey: Chord,
}

/// The pad colours offered in the editor (new pads take them in turn).
pub const COLORS: [Rgba8; 8] = [
    Rgba8::new(0x3b, 0x82, 0xf6, 255),
    Rgba8::new(0xef, 0x44, 0x44, 255),
    Rgba8::new(0x22, 0xc5, 0x5e, 255),
    Rgba8::new(0xf5, 0x9e, 0x0b, 255),
    Rgba8::new(0xa8, 0x55, 0xf7, 255),
    Rgba8::new(0xec, 0x48, 0x99, 255),
    Rgba8::new(0x14, 0xb8, 0xa6, 255),
    Rgba8::new(0x64, 0x74, 0x8b, 255),
];

fn default_color() -> Rgba8 {
    COLORS[0]
}

impl Pad {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: PadId::new(),
            name: name.into(),
            icon: String::new(),
            color: default_color(),
            sound: None,
            visual: None,
            hear: Hear::default(),
            again: Again::default(),
            hotkey: Chord::default(),
        }
    }

    /// A pad for a dropped or chosen file: a sound pad for audio, a visual pad for pictures
    /// and videos, named after the file. `None` for other files.
    pub fn from_file(path: &str) -> Option<Self> {
        let p = std::path::Path::new(path);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let name = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Pad")
            .replace(['_', '-'], " ");
        let mut pad = Pad::new(name.trim());
        if SOUND_FILES.contains(&ext.as_str()) {
            pad.sound = Some(PadSound::new(path));
        } else if VISUAL_FILES.contains(&ext.as_str()) {
            pad.visual = Some(PadVisual::new(path));
        } else {
            return None;
        }
        Some(pad)
    }

    /// The files the pad uses.
    pub fn files(&self) -> Vec<&str> {
        self.sound
            .iter()
            .map(|s| s.file.as_str())
            .chain(self.visual.iter().map(|v| v.file.as_str()))
            .filter(|f| !f.is_empty())
            .collect()
    }
}

/// Sound files a pad plays.
pub const SOUND_FILES: &[&str] = &["wav", "ogg", "mp3", "flac", "opus", "m4a"];
/// Pictures and videos a pad shows.
pub const VISUAL_FILES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "apng", "webm", "mp4"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadSound {
    pub file: String,
    /// 0..1.
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Seconds into the file it starts at.
    #[serde(default)]
    pub start: f32,
    /// Seconds into the file it stops at (0: the end).
    #[serde(default)]
    pub end: f32,
}

fn default_volume() -> f32 {
    0.8
}

impl PadSound {
    pub fn new(file: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            volume: default_volume(),
            start: 0.0,
            end: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadVisual {
    pub file: String,
    #[serde(default)]
    pub place: Place,
    /// Width as a share of the canvas width (0.05..1).
    #[serde(default = "default_size")]
    pub size: f32,
    /// How long it stays, in seconds (0: a video's own length; pictures stay 3 s).
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub animation: PadAnimation,
    /// The canvases that show it (empty: all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub canvases: Vec<CanvasId>,
}

fn default_size() -> f32 {
    0.35
}

impl PadVisual {
    pub fn new(file: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            place: Place::default(),
            size: default_size(),
            seconds: 0.0,
            animation: PadAnimation::default(),
            canvases: Vec::new(),
        }
    }

    pub fn shows_on(&self, canvas: CanvasId) -> bool {
        self.canvases.is_empty() || self.canvases.contains(&canvas)
    }
}

/// Who hears a pad's sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hear {
    /// The stream (and recordings) and the streamer.
    #[default]
    Both,
    /// The stream only.
    Stream,
    /// The streamer only (monitoring).
    Me,
}

/// What pressing a pad that is still playing does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Again {
    /// Starts it over.
    #[default]
    Restart,
    /// Stops it.
    Stop,
    /// Plays it again over itself.
    Layer,
}

/// Where a visual shows on the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Place {
    pub const ALL: [Place; 9] = [
        Place::TopLeft,
        Place::Top,
        Place::TopRight,
        Place::Left,
        Place::Center,
        Place::Right,
        Place::BottomLeft,
        Place::Bottom,
        Place::BottomRight,
    ];

    /// The anchor as fractions of the canvas (0, 0.5 or 1 each way).
    pub fn anchor(self) -> (f32, f32) {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(4);
        ((i % 3) as f32 / 2.0, (i / 3) as f32 / 2.0)
    }
}

/// How a visual comes in and goes out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadAnimation {
    None,
    #[default]
    Fade,
    Pop,
    Slide,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_from_files() {
        let horn = Pad::from_file("C:/sounds/air_horn.mp3").unwrap();
        assert_eq!(horn.name, "air horn");
        assert!(horn.sound.is_some() && horn.visual.is_none());
        let confetti = Pad::from_file("/x/confetti.webm").unwrap();
        assert!(confetti.visual.is_some() && confetti.sound.is_none());
        assert!(Pad::from_file("notes.txt").is_none());
    }

    #[test]
    fn finds_pads_and_what_the_board_needs() {
        let mut board = Soundboard::default();
        assert!(board.is_empty());
        let mut page = PadPage::new("Memes");
        let mut me = Pad::from_file("bruh.ogg").unwrap();
        me.hear = Hear::Me;
        let id = me.id;
        page.pads.push(me);
        board.pages.push(page);
        assert_eq!(board.by_name(" BRUH ").map(|p| p.id), Some(id));
        assert_eq!(board.by_name(&id.to_string()).map(|p| p.id), Some(id));
        assert_eq!(board.position(id), Some((0, 0)));
        assert!(
            !board.reaches_stream(),
            "a me-only pad stays off the stream"
        );
        assert!(!board.has_visuals());
        board.find_mut(id).unwrap().hear = Hear::Both;
        assert!(board.reaches_stream());
    }

    #[test]
    fn places_anchor_at_the_edges() {
        assert_eq!(Place::TopLeft.anchor(), (0.0, 0.0));
        assert_eq!(Place::Center.anchor(), (0.5, 0.5));
        assert_eq!(Place::BottomRight.anchor(), (1.0, 1.0));
        assert_eq!(Place::Right.anchor(), (1.0, 0.5));
    }

    #[test]
    fn old_files_and_defaults_load() {
        let pad: Pad = serde_json::from_str(
            r#"{"id":"0190e3c4-0000-7000-8000-000000000000","name":"Horn","sound":{"file":"h.wav"}}"#,
        )
        .unwrap();
        assert_eq!(pad.sound.unwrap().volume, 0.8);
        assert_eq!((pad.hear, pad.again), (Hear::Both, Again::Restart));
    }
}
