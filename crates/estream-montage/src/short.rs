//! Shorts (the `add-quick-shorts` change): a short is a montage with one part of one clip as
//! its content, between a template's intro and outro, in the template's format and framing.
//!
//! A [`ShortTemplate`] holds the look (format, framing, intro, outro, end fade) and the text a
//! post starts with (title pattern, description, tags, YouTube privacy).

use crate::assemble::BOOKEND_TRANSITION;
use crate::model::{Format, Framing, Montage, Role, Segment, Shape};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Who can see a video uploaded to YouTube.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Privacy {
    Private,
    #[default]
    Unlisted,
    Public,
}

impl Privacy {
    pub const ALL: [Privacy; 3] = [Privacy::Private, Privacy::Unlisted, Privacy::Public];

    pub fn label(self) -> &'static str {
        match self {
            Privacy::Private => "Private",
            Privacy::Unlisted => "Unlisted",
            Privacy::Public => "Public",
        }
    }

    /// YouTube's `status.privacyStatus`.
    pub fn api(self) -> &'static str {
        match self {
            Privacy::Private => "private",
            Privacy::Unlisted => "unlisted",
            Privacy::Public => "public",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(1)
    }

    pub fn at(index: usize) -> Privacy {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// The title pattern a new template starts with.
pub const DEFAULT_TITLE: &str = "{title} #shorts";
/// The end fade a new template starts with (seconds).
pub const DEFAULT_FADE: f32 = 0.5;

/// A named preset for shorts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortTemplate {
    /// Stable, for the default and the picker.
    pub id: u64,
    pub name: String,
    pub format: Format,
    pub framing: Framing,
    /// Played whole before the clip.
    pub intro: Option<PathBuf>,
    /// Played whole after the clip.
    pub outro: Option<PathBuf>,
    /// Seconds of fade to black at the very end.
    pub fade_out: f32,
    /// A page over the short: a logo or a whole layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<crate::overlay::Overlay>,
    /// The title, with `{title}`, `{game}` and `{date}` filled from the clip.
    pub title: String,
    pub description: String,
    /// Comma-separated.
    pub tags: String,
    pub privacy: Privacy,
}

impl Default for ShortTemplate {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Short".into(),
            format: Format::of_shape(Shape::Vertical, 1080, 60),
            framing: Framing::Frosted,
            intro: None,
            outro: None,
            fade_out: DEFAULT_FADE,
            overlay: None,
            title: DEFAULT_TITLE.into(),
            description: String::new(),
            tags: String::new(),
            privacy: Privacy::Unlisted,
        }
    }
}

impl ShortTemplate {
    /// The first template: 9:16 1080p60, Frosted, unlisted, with the montage intro and outro.
    pub fn first(intro: Option<PathBuf>, outro: Option<PathBuf>) -> Self {
        Self {
            intro,
            outro,
            ..Self::default()
        }
    }

    /// The tags, trimmed, without empty ones or repeats (case ignored).
    pub fn tag_list(&self) -> Vec<String> {
        tag_list(&self.tags)
    }
}

/// `tags` (comma-separated) trimmed, without empty ones, `#` or repeats (case ignored).
pub fn tag_list(tags: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags.split(',') {
        let t = t.trim().trim_start_matches('#').trim();
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(t)) {
            out.push(t.to_owned());
        }
    }
    out
}

/// A free id for a new template.
pub fn next_id(templates: &[ShortTemplate]) -> u64 {
    templates.iter().map(|t| t.id).max().unwrap_or(0) + 1
}

/// `pattern` with `{title}`, `{game}` and `{date}` filled in. An empty game leaves no stray
/// spaces or separators behind ("{game}: {title}" without a game is just the title).
pub fn fill_title(pattern: &str, title: &str, game: Option<&str>, date: &str) -> String {
    let game = game.unwrap_or("").trim();
    let mut out = pattern
        .replace("{title}", title.trim())
        .replace("{date}", date.trim());
    if game.is_empty() {
        // Drop the placeholder with a separator next to it.
        for gone in [
            "{game} - ",
            " - {game}",
            "{game}: ",
            " | {game}",
            "{game} | ",
            "({game})",
            "[{game}]",
        ] {
            out = out.replace(gone, "");
        }
    }
    out = out.replace("{game}", game);
    let mut tidy = String::with_capacity(out.len());
    for word in out.split_whitespace() {
        if !tidy.is_empty() {
            tidy.push(' ');
        }
        tidy.push_str(word);
    }
    tidy
}

/// What a short is made of: the clip, the part of it to use, and the intro and outro lengths
/// (0 when that file has none or can't be read).
#[derive(Clone, Debug, PartialEq)]
pub struct ShortSource<'a> {
    pub name: &'a str,
    pub clip: &'a Path,
    pub start: f64,
    pub end: f64,
    /// Event times in the clip (seconds).
    pub events: &'a [f64],
    pub intro_secs: f64,
    pub outro_secs: f64,
}

/// The short as a montage: intro, the clip from `start` to `end`, outro, crossfades between
/// them, in the template's format and framing, with its end fade.
pub fn build(template: &ShortTemplate, source: &ShortSource<'_>) -> Montage {
    let mut m = Montage::new(source.name, template.format);
    m.framing = template.framing;
    m.fade_out = template.fade_out.max(0.0);
    m.overlay = template.overlay.clone();
    if let Some(intro) = template.intro.as_ref().filter(|_| source.intro_secs > 0.0) {
        let id = m.new_id();
        m.segments
            .push(Segment::bookend(id, intro, source.intro_secs, Role::Intro));
    }
    let (start, end) = (
        source.start.max(0.0),
        source
            .end
            .max(source.start.max(0.0) + crate::model::MIN_SEGMENT),
    );
    let id = m.new_id();
    let mut clip = Segment::new(id, source.clip, start, end);
    clip.events = source
        .events
        .iter()
        .copied()
        .filter(|t| *t >= start && *t <= end)
        .collect();
    m.segments.push(clip);
    if let Some(outro) = template.outro.as_ref().filter(|_| source.outro_secs > 0.0) {
        let id = m.new_id();
        m.segments
            .push(Segment::bookend(id, outro, source.outro_secs, Role::Outro));
    }
    m.transitions = vec![BOOKEND_TRANSITION; m.segments.len() - 1];
    m.normalize();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_without_fields_loads_with_defaults() {
        let t: ShortTemplate = serde_json::from_str(r#"{"name":"Mine"}"#).unwrap();
        assert_eq!(t.name, "Mine");
        assert_eq!(
            (t.format.width, t.format.height, t.format.fps),
            (1080, 1920, 60)
        );
        assert_eq!(t.framing, Framing::Frosted);
        assert_eq!(t.privacy, Privacy::Unlisted);
        assert_eq!(t.title, DEFAULT_TITLE);
    }

    #[test]
    fn the_first_template_uses_the_montage_bookends() {
        let t = ShortTemplate::first(Some("in.mp4".into()), Some("out.mp4".into()));
        assert_eq!(t.intro.as_deref(), Some(Path::new("in.mp4")));
        assert_eq!(t.outro.as_deref(), Some(Path::new("out.mp4")));
        assert_eq!(t.format.shape(), Shape::Vertical);
        assert_eq!(t.privacy, Privacy::Unlisted);
    }

    #[test]
    fn title_patterns_are_filled() {
        assert_eq!(
            fill_title("{title} #shorts", "Clutch ace", None, "Dec 24, 2026"),
            "Clutch ace #shorts"
        );
        assert_eq!(
            fill_title("{game}: {title} ({date})", "Ace", Some("Bodycam"), "Dec 24"),
            "Bodycam: Ace (Dec 24)"
        );
        assert_eq!(
            fill_title("{game}: {title} ({date})", "Ace", None, "Dec 24"),
            "Ace (Dec 24)"
        );
        assert_eq!(fill_title("{title} - {game}", "Ace", Some(" "), ""), "Ace");
        assert_eq!(fill_title("  {title}   {game} ", "Ace", None, ""), "Ace");
    }

    #[test]
    fn tags_are_split_and_tidied() {
        assert_eq!(
            tag_list(" shorts, #gaming,,Shorts , clutch "),
            vec!["shorts", "gaming", "clutch"]
        );
        assert!(tag_list("").is_empty());
    }

    #[test]
    fn a_short_is_intro_clip_and_outro() {
        let t = ShortTemplate::first(Some("in.mp4".into()), Some("out.mp4".into()));
        let m = build(
            &t,
            &ShortSource {
                name: "Ace",
                clip: Path::new("clip.mkv"),
                start: 12.0,
                end: 40.0,
                events: &[5.0, 20.0, 41.0],
                intro_secs: 3.0,
                outro_secs: 4.0,
            },
        );
        assert_eq!(m.format, t.format);
        assert_eq!(m.framing, Framing::Frosted);
        assert_eq!(m.segments.len(), 3);
        assert_eq!((m.intro(), m.outro()), (Some(0), Some(2)));
        let clip = &m.segments[1];
        assert_eq!((clip.src_in, clip.src_out), (12.0, 40.0));
        assert_eq!(clip.events, vec![20.0]);
        assert_eq!(m.transitions, vec![BOOKEND_TRANSITION; 2]);
        assert_eq!(m.fade_out, DEFAULT_FADE);
        // 3 + 28 + 4, less the two crossfades.
        assert!((m.duration() - (35.0 - 0.8)).abs() < 1e-6);
    }

    #[test]
    fn a_short_without_bookends_is_just_the_clip() {
        let t = ShortTemplate {
            intro: Some("gone.mp4".into()),
            ..ShortTemplate::default()
        };
        let m = build(
            &t,
            &ShortSource {
                name: "Ace",
                clip: Path::new("clip.mkv"),
                start: 0.0,
                end: 10.0,
                events: &[],
                // The intro file couldn't be read.
                intro_secs: 0.0,
                outro_secs: 0.0,
            },
        );
        assert_eq!(m.segments.len(), 1);
        assert!(m.transitions.is_empty());
        assert_eq!(m.intro(), None);
    }
}
