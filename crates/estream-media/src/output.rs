//! Recording and replay-buffer outputs. Each subscribes to a shared encoder session (see
//! [`crate::hub`]): outputs with the same video settings on the same canvas encode once.

use crate::MediaError;
use crate::hub::{Kind, Subscription};
use crate::mux::remux_without;
use crate::settings::{Container, RecordingSettings};
use crossbeam_channel::{Receiver, Sender, TrySendError};
use estream_audio::{BLOCK, Block, TRACKS, TrackSink};
use estream_core::{CanvasId, SourceId, Timestamp};
use estream_engine::Engine;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Live statistics of an output.
#[derive(Debug, Default)]
pub struct OutputStats {
    pub frames: AtomicU64,
    pub bytes: AtomicU64,
    /// Frames dropped before reaching the encoder.
    pub dropped: AtomicU64,
    /// Milliseconds of audio that never arrived and were filled with silence.
    pub audio_gap_ms: AtomicU64,
    pub encoder: Mutex<String>,
    /// The encoder takes frames straight from the GPU (no CPU readback).
    pub gpu_frames: AtomicBool,
    /// Set if the output failed while running.
    pub error: Mutex<Option<String>>,
}

pub(crate) struct AudioChunk {
    pub(crate) timestamp: Timestamp,
    pub(crate) tracks: [Block; TRACKS],
    /// Each source track's block (`None` when no pooled buffer was free: encoded as silence).
    pub(crate) sources: Option<Vec<Block>>,
}

/// Audio chunks queued between the mixer and an encoder session's thread.
pub(crate) const AUDIO_QUEUE: usize = 64;
/// At most this many source tracks per file; later sources are only in the mixed tracks.
pub const MAX_SOURCE_TRACKS: usize = 16;
/// A source counts as heard in a block whose peak is above this (−60 dBFS).
pub(crate) const HEARD_PEAK: f32 = 0.001;

/// Forwards mixer blocks to an encoder session's thread. Source blocks travel in buffers from
/// a fixed pool that the session's thread hands back, so the audio thread never allocates.
pub(crate) struct ChannelSink {
    pub(crate) tx: Sender<AudioChunk>,
    pub(crate) closed: Arc<AtomicBool>,
    pub(crate) sources: Vec<SourceId>,
    pub(crate) pool: Receiver<Vec<Block>>,
    pub(crate) pool_return: Sender<Vec<Block>>,
    pub(crate) pending: Option<Vec<Block>>,
}

impl TrackSink for ChannelSink {
    fn push(&mut self, timestamp: Timestamp, tracks: &[Block; TRACKS]) {
        let chunk = AudioChunk {
            timestamp,
            tracks: tracks.clone(),
            sources: self.pending.take(),
        };
        if let Err(TrySendError::Full(c) | TrySendError::Disconnected(c)) = self.tx.try_send(chunk)
            && let Some(buffer) = c.sources
        {
            let _ = self.pool_return.try_send(buffer);
        }
    }

    fn sources(&self) -> &[SourceId] {
        &self.sources
    }

    fn push_source(&mut self, slot: usize, block: &Block) {
        if self.pending.is_none() {
            self.pending = self.pool.try_recv().ok();
        }
        if let Some(target) = self.pending.as_mut().and_then(|p| p.get_mut(slot)) {
            target.clone_from(block);
        }
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

/// A clip written from the replay buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedClip {
    pub path: PathBuf,
    /// Engine-clock time of the clip's first frame (a keyframe at or before the request).
    pub start: Timestamp,
    /// Engine-clock time of the clip's last frame.
    pub end: Timestamp,
}

/// How far (in samples, 20 ms) audio may stray from the clock before it is realigned.
const RESYNC_SAMPLES: i64 = 2 * BLOCK as i64;

/// What to do with an audio block due at sample `at` when the encoder is at sample `next`.
#[derive(Debug, PartialEq)]
pub(crate) enum Realign {
    Keep,
    /// Audio went missing: fill this many samples of silence first.
    Pad(usize),
    /// The block is for time already covered.
    Drop,
}

pub(crate) fn realign(at: i64, next: i64) -> Realign {
    match at - next {
        d if d > RESYNC_SAMPLES => Realign::Pad(d as usize),
        d if d < -RESYNC_SAMPLES => Realign::Drop,
        _ => Realign::Keep,
    }
}

/// The longest replay buffer, in seconds (clip mode needs room for post-roll).
pub const MAX_REPLAY_SECONDS: u32 = 600;

/// Replays are saved as MP4 for easy sharing, unless MOV was chosen.
pub(crate) fn replay_container(settings: &RecordingSettings) -> Container {
    match settings.container {
        Container::Mov => Container::Mov,
        _ => Container::Mp4,
    }
}

/// The canvas a recording setting refers to, falling back to the first canvas when the
/// stored id isn't in this collection.
pub(crate) fn resolve_canvas(engine: &Engine, wanted: Option<CanvasId>) -> Option<CanvasId> {
    let snapshot = engine.snapshot();
    wanted
        .filter(|id| snapshot.canvas(*id).is_some())
        .or_else(|| snapshot.canvases.first().map(|c| c.id))
}

/// A running recording (one file per recorded canvas).
pub struct Recording {
    /// Main canvas first.
    sessions: Vec<(Subscription, PathBuf)>,
    /// The main file.
    pub path: PathBuf,
    settings: RecordingSettings,
}

impl Recording {
    /// Every file being written (one per recorded canvas, main first).
    pub fn paths(&self) -> impl Iterator<Item = &std::path::Path> {
        self.sessions.iter().map(|(_, p)| p.as_path())
    }

    pub fn start(engine: &Engine, settings: &RecordingSettings) -> Result<Self, MediaError> {
        let snapshot = engine.snapshot();
        let main = resolve_canvas(engine, settings.canvas)
            .ok_or_else(|| MediaError::Engine("there is no canvas to record".into()))?;
        let mut canvases = vec![main];
        if settings.all_canvases {
            canvases.extend(
                snapshot
                    .canvases
                    .iter()
                    .map(|c| c.id)
                    .filter(|c| *c != main),
            );
        }
        let mut sessions = Vec::new();
        for (i, canvas) in canvases.into_iter().enumerate() {
            let name = snapshot.canvas(canvas).map_or("", |c| c.name.as_str());
            // Extra canvases get their name in the file name when the pattern leaves it out.
            let suffix = if i == 0 || name.is_empty() || settings.filename.contains("{canvas}") {
                String::new()
            } else {
                format!(" ({name})")
            };
            let path = settings.next_path(name, &suffix, settings.container);
            let per_canvas = RecordingSettings {
                canvas: Some(canvas),
                ..settings.clone()
            };
            match Subscription::start(engine, &per_canvas, Kind::File(path.clone())) {
                Ok(session) => {
                    tracing::info!(path = %path.display(), "recording started");
                    sessions.push((session, path));
                }
                Err(e) => {
                    // Don't leave half a recording running.
                    for (s, _) in sessions {
                        let _ = s.stop(engine);
                    }
                    return Err(e);
                }
            }
        }
        let path = sessions[0].1.clone();
        Ok(Self {
            sessions,
            path,
            settings: settings.clone(),
        })
    }

    /// Statistics of the main canvas's recording.
    pub fn stats(&self) -> &Arc<OutputStats> {
        &self.sessions[0].0.stats
    }

    /// Number of files being written.
    pub fn file_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn elapsed(&self) -> Duration {
        self.sessions[0].0.started.elapsed()
    }

    /// Updates the dropped-frame counters from the engine.
    pub fn poll(&self, engine: &Engine) {
        for (s, _) in &self.sessions {
            s.update_dropped(engine);
        }
    }

    /// Stops and finalizes the main file. Returns its final path (the MP4 if remuxed).
    pub fn stop(self, engine: &Engine) -> Result<PathBuf, MediaError> {
        self.stop_all(engine)?
            .into_iter()
            .next()
            .ok_or_else(|| MediaError::Engine("nothing was recorded".into()))
    }

    /// Stops every canvas's recording. Returns the final paths, main canvas first.
    pub fn stop_all(self, engine: &Engine) -> Result<Vec<PathBuf>, MediaError> {
        let mut result = Ok(());
        let mut paths = Vec::new();
        // Leave every session first so all files finish in parallel.
        let mut sessions = self.sessions;
        for (s, _) in &mut sessions {
            s.detach(engine);
        }
        for (session, path) in sessions {
            let silent = match session.join() {
                Ok(silent) => silent,
                Err(e) => {
                    result = Err(e);
                    Vec::new()
                }
            };
            tracing::info!(path = %path.display(), "recording stopped");
            let mut final_path = path.clone();
            if self.settings.auto_remux && self.settings.container == Container::Mkv {
                let mp4 = path.with_extension("mp4");
                // The MP4 leaves out source tracks whose source was never heard.
                match remux_without(&path, &mp4, Container::Mp4, &silent) {
                    Ok(()) => final_path = mp4,
                    Err(e) => tracing::warn!(error = %e, "remux to MP4 failed; keeping MKV"),
                }
            }
            paths.push(final_path);
        }
        result.map(|()| paths)
    }
}

/// A running replay buffer.
pub struct ReplayBuffer {
    session: Subscription,
}

impl ReplayBuffer {
    pub fn start(engine: &Engine, settings: &RecordingSettings) -> Result<Self, MediaError> {
        let session = Subscription::start(engine, &settings.for_replay(), Kind::Replay)?;
        Ok(Self { session })
    }

    pub fn stats(&self) -> &Arc<OutputStats> {
        &self.session.stats
    }

    /// Saves the buffered seconds to a new file; the buffer keeps running.
    pub fn save(&self) -> Result<PathBuf, MediaError> {
        self.session
            .save_replay()
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| MediaError::Engine("saving the replay timed out".into()))?
    }

    /// Asks the buffer to save the engine-clock window `from..=to` to `path`. The clip starts
    /// at the last keyframe at or before `from`. The result arrives on the returned channel
    /// once the file is written, so the caller never waits on the disk.
    pub fn save_range(
        &self,
        from: Timestamp,
        to: Timestamp,
        path: PathBuf,
        container: Container,
    ) -> Receiver<Result<SavedClip, MediaError>> {
        self.session.save_range(from, to, path, container)
    }

    pub fn stop(self, engine: &Engine) -> Result<(), MediaError> {
        self.session.stop(engine).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_on_time_is_kept() {
        assert_eq!(realign(48_000, 48_000), Realign::Keep);
        // Rounding and one block of jitter stay within the window.
        assert_eq!(realign(48_000 + BLOCK as i64, 48_000), Realign::Keep);
        assert_eq!(realign(48_000 - BLOCK as i64, 48_000), Realign::Keep);
    }

    #[test]
    fn missing_audio_is_filled_with_silence() {
        // A 300 ms stall: the block is due 14 400 samples after where the encoder is.
        assert_eq!(realign(62_400, 48_000), Realign::Pad(14_400));
    }

    #[test]
    fn stale_audio_is_dropped() {
        assert_eq!(realign(48_000, 48_000 + 3 * BLOCK as i64), Realign::Drop);
    }
}
