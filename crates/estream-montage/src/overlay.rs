//! Overlays of shorts (the `add-short-overlays` change): a transparent page over the picture.
//! This crate only knows when an overlay shows and where it goes in the drawing order; a
//! [`LayerSource`] from the app draws the page itself.

use crate::model::Montage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Which part of the timeline an overlay covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    /// The content between the intro and the outro.
    #[default]
    Clip,
    /// The intro and the outro too.
    Whole,
}

/// A page over the picture, with the values of its inputs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    /// `template:shorts/<name>/index.html`, or the path of an HTML file.
    pub page: String,
    /// The page's inputs by settings key (`field_<id>`), as browser sources keep them.
    pub values: serde_json::Map<String, Value>,
    pub span: Span,
}

/// An overlay's picture: straight-alpha sRGB RGBA, `width * height * 4` bytes.
pub struct LayerPicture<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
    /// Differs from the picture returned before.
    pub changed: bool,
    /// Is the picture of the time asked for (a preview may get an earlier one meanwhile).
    pub current: bool,
}

/// Draws overlays. One per [`crate::render::Renderer`].
pub trait LayerSource: Send {
    /// `overlay` at `size` pixels, `seconds` after it first shows. With `exact` it waits for
    /// that very picture; without, it returns the newest there is (`None` before the first).
    fn picture(
        &mut self,
        overlay: &Overlay,
        size: (u32, u32),
        seconds: f64,
        exact: bool,
    ) -> Result<Option<LayerPicture<'_>>, String>;
}

impl Montage {
    /// The overlay's own time and opacity at timeline time `t`; `None` while it doesn't show.
    /// Over the clip only, it fades with the transitions into and out of the clip.
    pub fn overlay_at(&self, t: f64) -> Option<(f64, f32)> {
        let overlay = self.overlay.as_ref()?;
        let layout = self.layout();
        let content = self.content();
        let (first, last) = match overlay.span {
            Span::Whole => (0, layout.len().checked_sub(1)?),
            Span::Clip => (content.start, content.end.checked_sub(1)?),
        };
        let (from, to) = (layout.get(first)?.start, layout.get(last)?.end);
        if t < from || t >= to {
            return None;
        }
        let ramp = |into: f64, length: f64| {
            if length > 0.0 {
                (into / length).clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        let lead = first
            .checked_sub(1)
            .map_or(0.0, |i| self.transition_length(i));
        let tail = self.transition_length(last);
        Some((
            t - from,
            ramp(t - from, lead).min(ramp(to - t, tail)) as f32,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Format, Role, Segment, Transition};

    /// A 2 s intro, a 10 s clip and a 3 s outro with 1 s crossfades.
    fn short(span: Span) -> Montage {
        let mut m = Montage::new("t", Format::VERTICAL);
        m.segments = vec![
            Segment::bookend(1, "in.mp4", 2.0, Role::Intro),
            Segment::new(2, "clip.mp4", 0.0, 10.0),
            Segment::bookend(3, "out.mp4", 3.0, Role::Outro),
        ];
        m.transitions = vec![Transition::Crossfade { secs: 1.0 }; 2];
        m.overlay = Some(Overlay {
            span,
            ..Overlay::default()
        });
        m
    }

    #[test]
    fn over_the_clip_it_fades_with_the_transitions() {
        // The clip is on the timeline from 1 s to 11 s.
        let m = short(Span::Clip);
        assert_eq!(m.overlay_at(0.9), None);
        assert_eq!(m.overlay_at(1.5), Some((0.5, 0.5)));
        assert_eq!(m.overlay_at(5.0), Some((4.0, 1.0)));
        assert_eq!(m.overlay_at(10.75), Some((9.75, 0.25)));
        assert_eq!(m.overlay_at(11.0), None);
    }

    #[test]
    fn over_the_whole_short_it_never_fades_by_itself() {
        let m = short(Span::Whole);
        assert_eq!(m.overlay_at(0.0), Some((0.0, 1.0)));
        assert_eq!(m.overlay_at(12.9).map(|o| o.1), Some(1.0));
        assert_eq!(m.overlay_at(13.0), None);
    }

    #[test]
    fn without_bookends_or_an_overlay() {
        let mut m = short(Span::Clip);
        m.segments = vec![Segment::new(1, "clip.mp4", 0.0, 4.0)];
        m.transitions.clear();
        assert_eq!(m.overlay_at(0.0), Some((0.0, 1.0)));
        m.overlay = None;
        assert_eq!(m.overlay_at(1.0), None);
        assert_eq!(Montage::default().overlay_at(0.0), None);
    }

    #[test]
    fn montages_and_templates_from_before_overlays_load_without_one() {
        let m: Montage = serde_json::from_str(r#"{ "version": 1, "name": "Old" }"#).unwrap();
        assert_eq!(m.overlay, None);
        assert!(!serde_json::to_string(&m).unwrap().contains("overlay"));
        let t: crate::short::ShortTemplate = serde_json::from_str(r#"{ "id": 3 }"#).unwrap();
        assert_eq!(t.overlay, None);
    }
}
