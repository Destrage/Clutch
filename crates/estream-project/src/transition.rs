//! Scene transitions (saved with the scene collection).

use estream_core::Rgba8;
use serde::{Deserialize, Serialize};

/// How the program changes from one scene to the next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration_ms: u32,
    /// "Move matching items": items in both scenes travel to their new place (`None` = off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moves: Option<crate::MoveSettings>,
    /// "Fade the sound": sources only in one of the two scenes fade out or in (`None` = off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<SoundFade>,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Fade,
            duration_ms: 300,
            moves: None,
            sound: None,
        }
    }
}

impl Transition {
    pub const CUT: Transition = Transition {
        kind: TransitionKind::Cut,
        duration_ms: 0,
        moves: None,
        sound: None,
    };

    /// True if this changes scenes instantly.
    pub fn is_instant(&self) -> bool {
        matches!(self.kind, TransitionKind::Cut) || self.duration_ms == 0
    }

    /// When the old scene's sounds fade out and the new scene's fade in, if "Fade the sound"
    /// is on. Overlapping for most kinds; around the switch point for a stinger; a Cut fades
    /// only the old sounds (over 500 ms when the length follows the transition).
    pub fn sound_windows(&self) -> Option<SoundWindows> {
        let sound = self.sound?;
        if self.is_instant() {
            let len = sound.length_ms.unwrap_or(SoundFade::CUT_MS);
            return Some(SoundWindows {
                fade_out: (0, len),
                fade_in: (0, 0),
            });
        }
        if let TransitionKind::Stinger { point_ms, .. } = &self.kind {
            let point = (*point_ms).min(self.duration_ms);
            return Some(match sound.length_ms {
                None => SoundWindows {
                    fade_out: (0, point),
                    fade_in: (point, self.duration_ms - point),
                },
                Some(len) => SoundWindows {
                    fade_out: (point - len.min(point), len.min(point)),
                    fade_in: (point, len),
                },
            });
        }
        let len = sound.length_ms.unwrap_or(self.duration_ms);
        Some(SoundWindows {
            fade_out: (0, len),
            fade_in: (0, len),
        })
    }
}

/// "Fade the sound" settings of a transition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundFade {
    /// Fade length (`None` = the transition's duration, 500 ms for a Cut).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<u32>,
}

impl SoundFade {
    /// The fade-out length of a Cut whose sound fade follows the transition.
    pub const CUT_MS: u32 = 500;
}

/// Sound fade timing, each as (start, length) in ms from the start of the scene change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundWindows {
    pub fade_out: (u32, u32),
    pub fade_in: (u32, u32),
}

/// Direction of movement for Slide, Swipe and Wipe: the way the new scene travels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];

    /// Unit vector of travel in canvas space (y down).
    pub fn vector(self) -> [f32; 2] {
        match self {
            Direction::Left => [-1.0, 0.0],
            Direction::Right => [1.0, 0.0],
            Direction::Up => [0.0, -1.0],
            Direction::Down => [0.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TransitionKind {
    /// Instant switch.
    Cut,
    /// Crossfade.
    #[default]
    Fade,
    /// Fade out to a color, then in to the new scene.
    FadeToColor { color: Rgba8 },
    /// Both scenes move: the new one pushes the old one out.
    Slide { direction: Direction },
    /// The new scene moves in over the old one.
    Swipe { direction: Direction },
    /// A moving edge reveals the new scene.
    Wipe { direction: Direction, softness: f32 },
    /// A video (ideally with alpha) played over the change; the scene switches at `point_ms`.
    Stinger { file: String, point_ms: u32 },
    /// A user WGSL function `transition(uv, progress) -> vec4<f32>`.
    Shader { code: String },
}

impl TransitionKind {
    pub fn label(&self) -> &'static str {
        match self {
            TransitionKind::Cut => "Cut",
            TransitionKind::Fade => "Fade",
            TransitionKind::FadeToColor { .. } => "Fade to color",
            TransitionKind::Slide { .. } => "Slide",
            TransitionKind::Swipe { .. } => "Swipe",
            TransitionKind::Wipe { .. } => "Wipe",
            TransitionKind::Stinger { .. } => "Stinger",
            TransitionKind::Shader { .. } => "Custom shader",
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trip_and_defaults() {
        let t = Transition {
            kind: TransitionKind::Wipe {
                direction: Direction::Up,
                softness: 0.2,
            },
            duration_ms: 700,
            moves: Some(crate::MoveSettings {
                ease: crate::Ease::Spring,
                curved: true,
            }),
            sound: None,
        };
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"type\":\"wipe\""), "{json}");
        assert_eq!(serde_json::from_str::<Transition>(&json).unwrap(), t);
        let d: Transition = serde_json::from_str("{}").unwrap();
        assert_eq!(d, Transition::default());
        assert_eq!(d.kind, TransitionKind::Fade);
        assert_eq!(d.duration_ms, 300);
        assert_eq!(d.moves, None, "moves stay off in older collections");
        assert_eq!(d.sound, None, "sound fades stay off in older collections");
        assert_eq!(d.sound_windows(), None);
        assert!(Transition::CUT.is_instant());
        assert!(
            Transition {
                duration_ms: 0,
                ..Default::default()
            }
            .is_instant()
        );
    }

    #[test]
    fn sound_fade_round_trip_and_windows() {
        let t = Transition {
            kind: TransitionKind::Fade,
            duration_ms: 1000,
            moves: None,
            sound: Some(SoundFade::default()),
        };
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"sound\":{}"), "{json}");
        assert_eq!(serde_json::from_str::<Transition>(&json).unwrap(), t);
        let w = t.sound_windows().unwrap();
        assert_eq!((w.fade_out, w.fade_in), ((0, 1000), (0, 1000)));

        let own = Transition {
            sound: Some(SoundFade {
                length_ms: Some(2000),
            }),
            ..t.clone()
        };
        assert_eq!(own.sound_windows().unwrap().fade_out, (0, 2000));

        let cut = Transition {
            sound: Some(SoundFade::default()),
            ..Transition::CUT
        };
        let w = cut.sound_windows().unwrap();
        assert_eq!((w.fade_out, w.fade_in), ((0, 500), (0, 0)));

        let stinger = Transition {
            kind: TransitionKind::Stinger {
                file: "s.webm".into(),
                point_ms: 440,
            },
            duration_ms: 1200,
            moves: None,
            sound: Some(SoundFade::default()),
        };
        let w = stinger.sound_windows().unwrap();
        assert_eq!((w.fade_out, w.fade_in), ((0, 440), (440, 760)));
        let short = Transition {
            sound: Some(SoundFade {
                length_ms: Some(200),
            }),
            ..stinger
        };
        let w = short.sound_windows().unwrap();
        assert_eq!((w.fade_out, w.fade_in), ((240, 200), (440, 200)));
    }
}
