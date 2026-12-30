//! Recording and replay-buffer outputs. Each subscribes to a shared encoder session (see
//! [`crate::hub`]): outputs with the same video settings on the same canvas encode once.

use crate::MediaError;
use crate::hub::{Feed, Gate, Kind, Subscription};
use crate::mux::remux_without;
use crate::settings::{Container, RecordingSettings, safe_name};
use crossbeam_channel::{Receiver, Sender, TrySendError};
use estream_audio::{BLOCK, Block, TRACKS, TrackSink};
use estream_core::{CanvasId, Rational, SourceId, Timestamp};
use estream_engine::{Engine, SourceStatus};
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
    /// Also take them while they aren't in the mix.
    pub(crate) hidden: bool,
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

    fn takes_hidden(&self) -> bool {
        self.hidden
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

/// At most this many sources are recorded by themselves at once: graphics drivers limit how many
/// videos they encode.
pub const MAX_SOURCE_RECORDINGS: usize = 4;

/// The size and frame rate `source`'s own file gets, or why it can't be recorded now.
pub fn source_format(
    engine: &Engine,
    source: SourceId,
    settings: &RecordingSettings,
) -> Result<(u32, u32, Rational), String> {
    let snapshot = engine.snapshot();
    let canvas = resolve_canvas(engine, settings.canvas)
        .and_then(|id| snapshot.canvas(id))
        .ok_or("there is no canvas")?;
    let info = engine.source_infos().get(&source).cloned();
    let info = info.ok_or("it is gone")?;
    if info.status == SourceStatus::Off {
        return Err("its camera is off".into());
    }
    let size = info.drawn.ok_or("it has no picture yet")?;
    let fps = canvas.fps.as_f64();
    // A camera with half the canvas's frames only repeats each one.
    let slow = info.frame_rate.is_some_and(|r| r <= fps * 0.5 + 0.5);
    let (w, h) = (size.width.round() as u32, size.height.round() as u32);
    let (width, height, half) = settings.source_file(w, h, fps, slow);
    if width < 160 || height < 64 {
        return Err("its picture is too small".into());
    }
    let den = canvas.fps.den.saturating_mul(if half { 2 } else { 1 });
    Ok((width, height, Rational::new(canvas.fps.num, den)))
}

/// A recording of one source by itself, in a file of its own.
pub struct SourceRecording {
    pub source: SourceId,
    /// The source's name when it started.
    pub name: String,
    pub path: PathBuf,
    output: CanvasId,
    session: Subscription,
    settings: RecordingSettings,
}

impl SourceRecording {
    pub fn start(
        engine: &Engine,
        source: SourceId,
        settings: &RecordingSettings,
    ) -> Result<Self, MediaError> {
        Self::start_with(engine, source, settings, None)
    }

    fn start_with(
        engine: &Engine,
        source: SourceId,
        settings: &RecordingSettings,
        gate: Option<Arc<Gate>>,
    ) -> Result<Self, MediaError> {
        let snapshot = engine.snapshot();
        let def = snapshot
            .source(source)
            .ok_or_else(|| MediaError::Engine("it is gone".into()))?;
        let (width, height, fps) =
            source_format(engine, source, settings).map_err(MediaError::Engine)?;
        let mix = resolve_canvas(engine, settings.canvas)
            .ok_or_else(|| MediaError::Engine("there is no canvas".into()))?;
        let canvas = snapshot.canvas(mix).map_or("", |c| c.name.as_str());
        let suffix = format!(" ({})", safe_name(&def.name));
        let path = settings.next_path(canvas, &suffix, settings.container);
        // "Only you hear it" stays out of every recording.
        let own = def.audio.monitoring != estream_engine::project::Monitoring::MonitorOnly
            && engine
                .registry()
                .get(&def.kind)
                .is_some_and(|t| t.has_audio());
        let settings = RecordingSettings {
            // The full mix, unless its own sound is enough.
            tracks: u8::from(settings.source_full_mix || !own),
            size: crate::settings::OutputSize::Canvas,
            half_fps: false,
            ..settings.clone()
        };
        let output =
            engine.add_source_output(source, (width, height), fps, settings.source_background);
        let feed = Feed {
            id: output,
            name: def.name.clone(),
            width,
            height,
            fps,
            mix,
            sources: own
                .then(|| (source, def.name.clone()))
                .into_iter()
                .collect(),
            alone: true,
        };
        let kind = Kind::File(path.clone());
        let session = Subscription::start_feed(engine, feed, &settings, kind, gate)
            .inspect_err(|_| engine.remove_source_output(output))?;
        tracing::info!(path = %path.display(), width, height, "source recording started");
        Ok(Self {
            source,
            name: def.name.clone(),
            path,
            output,
            session,
            settings,
        })
    }

    pub fn stats(&self) -> &Arc<OutputStats> {
        &self.session.stats
    }

    pub fn elapsed(&self) -> Duration {
        self.session.started.elapsed()
    }

    /// Updates the dropped-frame counter from the engine.
    pub fn poll(&self, engine: &Engine) {
        self.session.update_dropped(engine);
    }

    fn detach(&mut self, engine: &Engine) {
        self.session.detach(engine);
        engine.remove_source_output(self.output);
    }

    /// Stops and finalizes the file. Returns its final path (the MP4 if remuxed).
    pub fn stop(mut self, engine: &Engine) -> Result<PathBuf, MediaError> {
        self.detach(engine);
        self.finish().1
    }

    /// Stops it and finalizes the file on a thread of its own: a long file takes a moment.
    pub fn stop_in_background(
        mut self,
        engine: &Engine,
    ) -> std::sync::mpsc::Receiver<Result<PathBuf, MediaError>> {
        self.detach(engine);
        let (tx, rx) = std::sync::mpsc::channel();
        let run = move || {
            let _ = tx.send(self.finish().1);
        };
        // Without a thread `self` is dropped, and the receiver hears that it ended.
        if let Err(e) = std::thread::Builder::new()
            .name("source-file".into())
            .spawn(run)
        {
            tracing::error!(error = %e, "couldn't finish a source recording");
        }
        rx
    }

    fn finish(self) -> (PathBuf, Result<PathBuf, MediaError>) {
        finish_file(self.session, self.path, &self.settings)
    }
}

/// Waits for a file that is ending and turns it into an MP4 if asked. Returns where it is, also
/// when its recording failed.
fn finish_file(
    session: Subscription,
    path: PathBuf,
    settings: &RecordingSettings,
) -> (PathBuf, Result<PathBuf, MediaError>) {
    let (silent, error) = match session.join() {
        Ok(silent) => (silent, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    tracing::info!(path = %path.display(), "recording stopped");
    let mut final_path = path.clone();
    if settings.auto_remux && settings.container == Container::Mkv {
        let mp4 = path.with_extension("mp4");
        // The MP4 leaves out source tracks whose source was never heard.
        match remux_without(&path, &mp4, Container::Mp4, &silent) {
            Ok(()) => final_path = mp4,
            Err(e) => tracing::warn!(error = %e, "remux to MP4 failed; keeping MKV"),
        }
    }
    (final_path.clone(), error.map_or(Ok(final_path), Err))
}

/// A running recording: one file per recorded canvas, and one per source taken along.
pub struct Recording {
    /// Main canvas first; empty when only sources are recorded.
    sessions: Vec<(Subscription, PathBuf)>,
    /// Sources that started, and stop, together with it.
    pub sources: Vec<SourceRecording>,
    /// Sources that should have, and why they didn't.
    pub left_out: Vec<(String, String)>,
    /// The main file.
    pub path: PathBuf,
    started: std::time::Instant,
    settings: RecordingSettings,
}

impl Recording {
    /// Every file being written (one per recorded canvas, main first, then the sources').
    pub fn paths(&self) -> impl Iterator<Item = &std::path::Path> {
        let sources = self.sources.iter().map(|s| s.path.as_path());
        self.sessions
            .iter()
            .map(|(_, p)| p.as_path())
            .chain(sources)
    }

    pub fn start(engine: &Engine, settings: &RecordingSettings) -> Result<Self, MediaError> {
        Self::start_with(engine, settings, &[])
    }

    /// Records the canvas, and each of `sources` to a file of its own that starts with the same
    /// moment. A source that can't be recorded doesn't hold up the rest. With `sources_only` no
    /// canvas is recorded, and it fails when none of the sources can be.
    pub fn start_with(
        engine: &Engine,
        settings: &RecordingSettings,
        sources: &[SourceId],
    ) -> Result<Self, MediaError> {
        let snapshot = engine.snapshot();
        let main = resolve_canvas(engine, settings.canvas)
            .ok_or_else(|| MediaError::Engine("there is no canvas to record".into()))?;
        let mut canvases = Vec::new();
        if !settings.sources_only {
            canvases.push(main);
        }
        if settings.all_canvases && !settings.sources_only {
            canvases.extend(
                snapshot
                    .canvases
                    .iter()
                    .map(|c| c.id)
                    .filter(|c| *c != main),
            );
        }
        let began = std::time::Instant::now();
        let gate = (!sources.is_empty()).then(|| Gate::new(engine, canvases.len() + sources.len()));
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
            let kind = Kind::File(path.clone());
            let started = Feed::canvas(engine, &per_canvas, &kind).and_then(|feed| {
                Subscription::start_feed(engine, feed, &per_canvas, kind, gate.clone())
            });
            match started {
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
        let mut started = Vec::new();
        let mut left_out = Vec::new();
        for &source in sources {
            match SourceRecording::start_with(engine, source, settings, gate.clone()) {
                Ok(s) => started.push(s),
                Err(e) => {
                    // The others don't wait for it.
                    if let Some(gate) = &gate {
                        gate.arrive();
                    }
                    let name = snapshot.source(source).map_or("", |s| s.name.as_str());
                    tracing::warn!(source = name, error = %e, "source not recorded");
                    left_out.push((name.to_owned(), e.to_string()));
                }
            }
        }
        let path = match (sessions.first(), started.first()) {
            (Some((_, path)), _) => path.clone(),
            (None, Some(source)) => source.path.clone(),
            (None, None) => {
                let why: Vec<String> = left_out
                    .iter()
                    .map(|(name, why)| format!("“{name}”: {why}"))
                    .collect();
                return Err(MediaError::Engine(if why.is_empty() {
                    "no source is marked to be recorded".into()
                } else {
                    why.join(", ")
                }));
            }
        };
        Ok(Self {
            started: began,
            sessions,
            sources: started,
            left_out,
            path,
            settings: settings.clone(),
        })
    }

    /// Statistics of the main canvas's recording (`None` when only sources are recorded).
    pub fn canvas_stats(&self) -> Option<&Arc<OutputStats>> {
        self.sessions.first().map(|(s, _)| &s.stats)
    }

    /// Statistics of the main file: the main canvas's, or the first source's. `None` once every
    /// source of a recording without a canvas has ended.
    pub fn stats(&self) -> Option<&Arc<OutputStats>> {
        self.canvas_stats()
            .or_else(|| self.sources.first().map(SourceRecording::stats))
    }

    /// Number of files being written.
    pub fn file_count(&self) -> usize {
        self.sessions.len() + self.sources.len()
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Updates the dropped-frame counters from the engine.
    pub fn poll(&self, engine: &Engine) {
        for (s, _) in &self.sessions {
            s.update_dropped(engine);
        }
        for s in &self.sources {
            s.poll(engine);
        }
    }

    /// Stops and finalizes the main file. Returns its final path (the MP4 if remuxed).
    pub fn stop(self, engine: &Engine) -> Result<PathBuf, MediaError> {
        self.stop_all(engine)?
            .into_iter()
            .next()
            .ok_or_else(|| MediaError::Engine("nothing was recorded".into()))
    }

    /// Stops every file. Returns the final paths, main canvas first and sources last.
    pub fn stop_all(self, engine: &Engine) -> Result<Vec<PathBuf>, MediaError> {
        let mut result = Ok(());
        let mut paths = Vec::new();
        // Leave every session first so all files finish in parallel.
        let mut sessions = self.sessions;
        let mut sources = self.sources;
        let only_sources = sessions.is_empty();
        let mut failed = None;
        for (s, _) in &mut sessions {
            s.detach(engine);
        }
        for s in &mut sources {
            s.detach(engine);
        }
        for (session, path) in sessions {
            let (path, done) = finish_file(session, path, &self.settings);
            if let Err(e) = done {
                result = Err(e);
            }
            paths.push(path);
        }
        for s in sources {
            let name = s.name.clone();
            let (path, done) = s.finish();
            // It doesn't make the recording itself a failed one, unless there is nothing else.
            if let Err(e) = done {
                tracing::error!(source = %name, error = %e, "source recording failed");
                if only_sources {
                    failed.get_or_insert(e);
                    continue;
                }
            }
            paths.push(path);
        }
        if let Some(e) = failed.filter(|_| paths.is_empty()) {
            result = Err(e);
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
