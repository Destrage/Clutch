//! Sounds for the streamer about problems while live: a lost, recovered or failed connection,
//! and a microphone left muted.

use estream_media::StreamState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A connection that keeps dropping is reported at most this often.
const LOST_EVERY: Duration = Duration::from_secs(30);
/// Destinations that fail one after the other within this time make one sound.
const STOPPED_EVERY: Duration = Duration::from_secs(5);
/// How long every microphone has to be muted.
const MUTED_FOR: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSound {
    Lost,
    Back,
    Stopped,
    MicMuted,
}

impl LiveSound {
    /// In the order Settings lists them.
    pub const ALL: [Self; 4] = [Self::Lost, Self::Back, Self::Stopped, Self::MicMuted];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lost => "Connection lost",
            Self::Back => "Connection back",
            Self::Stopped => "Stream stopped by an error",
            Self::MicMuted => "Microphone left muted",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Lost => "Clutch is reconnecting.",
            Self::Back => "Every destination that dropped is live again.",
            Self::Stopped => {
                "Clutch gave up on a destination. Ending the stream yourself is silent."
            }
            Self::MicMuted => {
                "Once, after every microphone has been muted for 30 seconds. Push to talk doesn't count."
            }
        }
    }

    fn file(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Lost => (
                "lost.wav",
                include_bytes!("../assets/live-sounds/lost.wav").as_slice(),
            ),
            Self::Back => (
                "back.wav",
                include_bytes!("../assets/live-sounds/back.wav").as_slice(),
            ),
            Self::Stopped => (
                "stopped.wav",
                include_bytes!("../assets/live-sounds/stopped.wav").as_slice(),
            ),
            Self::MicMuted => (
                "mic-muted.wav",
                include_bytes!("../assets/live-sounds/mic-muted.wav").as_slice(),
            ),
        }
    }

    /// The sound as a file, for the sound player.
    pub fn path(self) -> Option<PathBuf> {
        let (name, bytes) = self.file();
        let dir = dirs::cache_dir()?.join("Clutch").join("live-sounds");
        let path = dir.join(name);
        if std::fs::read(&path).ok().as_deref() == Some(bytes) {
            return Some(path);
        }
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, bytes)) {
            Ok(()) => Some(path),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "live sound not written");
                None
            }
        }
    }
}

/// Which sounds play, and how loud (0..1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSoundSettings {
    pub lost: bool,
    pub back: bool,
    pub stopped: bool,
    pub mic_muted: bool,
    pub volume: f32,
}

impl Default for LiveSoundSettings {
    fn default() -> Self {
        Self {
            lost: true,
            back: true,
            stopped: true,
            mic_muted: false,
            volume: 0.8,
        }
    }
}

impl LiveSoundSettings {
    pub fn on(&self, sound: LiveSound) -> bool {
        match sound {
            LiveSound::Lost => self.lost,
            LiveSound::Back => self.back,
            LiveSound::Stopped => self.stopped,
            LiveSound::MicMuted => self.mic_muted,
        }
    }

    pub fn set(&mut self, sound: LiveSound, on: bool) {
        *match sound {
            LiveSound::Lost => &mut self.lost,
            LiveSound::Back => &mut self.back,
            LiveSound::Stopped => &mut self.stopped,
            LiveSound::MicMuted => &mut self.mic_muted,
        } = on;
    }
}

/// Decides when a sound is due, from what the stream looks like at each check.
#[derive(Default)]
pub struct LiveSounds {
    /// The last state of each destination of the running stream.
    states: HashMap<usize, StreamState>,
    lost_at: Option<Instant>,
    stopped_at: Option<Instant>,
    /// The connections down now were reported.
    reported: bool,
    /// One that was down is live again.
    recovered: bool,
    muted_since: Option<Instant>,
    mute_reported: bool,
}

impl LiveSounds {
    /// Takes each destination's state and whether it ended with an error (empty: no stream).
    pub fn connections(
        &mut self,
        now: Instant,
        destinations: &[(usize, StreamState, bool)],
    ) -> Option<LiveSound> {
        if destinations.is_empty() {
            self.states.clear();
            (self.reported, self.recovered) = (false, false);
            return None;
        }
        let mut failed = false;
        for &(k, state, error) in destinations {
            let before = self.states.insert(k, state);
            let was_up = matches!(before, Some(StreamState::Live | StreamState::Reconnecting));
            failed |= was_up && state == StreamState::Stopped && error;
            self.recovered |=
                before == Some(StreamState::Reconnecting) && state == StreamState::Live;
        }
        let down = destinations
            .iter()
            .any(|(_, s, _)| *s == StreamState::Reconnecting);
        let due =
            |last: Option<Instant>, every| last.is_none_or(|t| now.duration_since(t) >= every);
        let (mut lost, mut back) = (false, false);
        if down {
            // A drop too soon after the last one waits, and is reported if it lasts.
            lost = !self.reported && due(self.lost_at, LOST_EVERY);
            self.reported |= lost;
        } else {
            back = self.reported && self.recovered;
            (self.reported, self.recovered) = (false, false);
        }
        if lost {
            self.lost_at = Some(now);
        }
        if failed && due(self.stopped_at, STOPPED_EVERY) {
            self.stopped_at = Some(now);
            return Some(LiveSound::Stopped);
        }
        match (lost, back) {
            (true, _) => Some(LiveSound::Lost),
            (_, true) => Some(LiveSound::Back),
            _ => None,
        }
    }

    /// Takes whether every microphone in the mix is muted while live.
    pub fn microphones(&mut self, now: Instant, muted: bool) -> Option<LiveSound> {
        if !muted {
            self.muted_since = None;
            self.mute_reported = false;
            return None;
        }
        let since = *self.muted_since.get_or_insert(now);
        if self.mute_reported || now.duration_since(since) < MUTED_FOR {
            return None;
        }
        self.mute_reported = true;
        Some(LiveSound::MicMuted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StreamState::{Connecting, Live, Reconnecting, Stopped};

    /// Feeds one state per destination, `at` seconds in.
    fn at(s: &mut LiveSounds, t0: Instant, at: u64, states: &[StreamState]) -> Option<LiveSound> {
        let d: Vec<_> = states
            .iter()
            .enumerate()
            .map(|(k, s)| (k, *s, *s == Stopped))
            .collect();
        s.connections(t0 + Duration::from_secs(at), &d)
    }

    #[test]
    fn lost_then_back() {
        let (mut s, t) = (LiveSounds::default(), Instant::now());
        assert_eq!(at(&mut s, t, 0, &[Connecting]), None);
        assert_eq!(at(&mut s, t, 1, &[Live]), None, "going live is silent");
        assert_eq!(at(&mut s, t, 9, &[Reconnecting]), Some(LiveSound::Lost));
        assert_eq!(at(&mut s, t, 10, &[Reconnecting]), None);
        assert_eq!(at(&mut s, t, 12, &[Live]), Some(LiveSound::Back));
        assert_eq!(at(&mut s, t, 13, &[Live]), None);
    }

    #[test]
    fn destinations_that_drop_together_make_one_sound() {
        let (mut s, t) = (LiveSounds::default(), Instant::now());
        at(&mut s, t, 0, &[Live, Live, Live]);
        assert_eq!(
            at(&mut s, t, 1, &[Reconnecting, Live, Reconnecting]),
            Some(LiveSound::Lost)
        );
        assert_eq!(at(&mut s, t, 2, &[Reconnecting; 3]), None);
        assert_eq!(at(&mut s, t, 3, &[Live, Reconnecting, Live]), None);
        assert_eq!(at(&mut s, t, 4, &[Live; 3]), Some(LiveSound::Back));
    }

    #[test]
    fn a_flapping_connection_is_reported_every_30_seconds() {
        let (mut s, t) = (LiveSounds::default(), Instant::now());
        at(&mut s, t, 0, &[Live]);
        assert_eq!(at(&mut s, t, 1, &[Reconnecting]), Some(LiveSound::Lost));
        assert_eq!(at(&mut s, t, 2, &[Live]), Some(LiveSound::Back));
        assert_eq!(at(&mut s, t, 5, &[Reconnecting]), None);
        assert_eq!(at(&mut s, t, 6, &[Live]), None, "it wasn't reported lost");
        assert_eq!(at(&mut s, t, 10, &[Reconnecting]), None);
        assert_eq!(
            at(&mut s, t, 31, &[Reconnecting]),
            Some(LiveSound::Lost),
            "still down when the wait is over"
        );
    }

    #[test]
    fn errors_sound_and_ending_the_stream_does_not() {
        let (mut s, t) = (LiveSounds::default(), Instant::now());
        at(&mut s, t, 0, &[Live, Live]);
        at(&mut s, t, 1, &[Reconnecting, Reconnecting]);
        assert_eq!(
            at(&mut s, t, 60, &[Stopped, Reconnecting]),
            Some(LiveSound::Stopped)
        );
        assert_eq!(at(&mut s, t, 62, &[Stopped, Stopped]), None, "same outage");
        assert_eq!(s.connections(t, &[]), None);

        // Ended by the user: stopped without an error, or the stream is simply gone.
        at(&mut s, t, 100, &[Live, Live]);
        let ended = [(0, Stopped, false), (1, Live, false)];
        assert_eq!(s.connections(t + Duration::from_secs(101), &ended), None);
        assert_eq!(s.connections(t + Duration::from_secs(102), &[]), None);

        // Never went live: the window is in front and says why.
        at(&mut s, t, 200, &[Connecting]);
        assert_eq!(at(&mut s, t, 201, &[Stopped]), None);
    }

    #[test]
    fn a_long_mute_sounds_once() {
        let (mut s, t) = (LiveSounds::default(), Instant::now());
        let sec = |n| t + Duration::from_secs(n);
        assert_eq!(s.microphones(sec(0), true), None);
        assert_eq!(s.microphones(sec(10), false), None, "a short mute");
        assert_eq!(s.microphones(sec(20), true), None);
        assert_eq!(s.microphones(sec(49), true), None);
        assert_eq!(s.microphones(sec(50), true), Some(LiveSound::MicMuted));
        assert_eq!(s.microphones(sec(500), true), None);
        s.microphones(sec(501), false);
        s.microphones(sec(502), true);
        assert_eq!(s.microphones(sec(532), true), Some(LiveSound::MicMuted));
    }

    #[test]
    fn only_the_microphone_sound_starts_off() {
        let mut s = LiveSoundSettings::default();
        for sound in LiveSound::ALL {
            assert_eq!(s.on(sound), sound != LiveSound::MicMuted);
            s.set(sound, false);
            assert!(!s.on(sound));
        }
    }
}
