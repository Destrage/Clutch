//! Shared encoder sessions: encode once, fan out. Outputs on the same canvas whose video
//! encoder settings match (a recording, the replay or clip buffer, stream destinations) use one
//! video encoder. Audio encoders inside a session are shared by codec, bitrate and input.
//!
//! Each output subscribes to a session and starts on a keyframe, with its packets rebased so
//! its file or stream starts at zero. Packets reach every output through its own handling: a
//! file has its own writer thread and queue, a stream destination its own send queue, and
//! replay saves are written from a snapshot on a helper thread. A slow output never holds up
//! the encoder or the other outputs.

use crate::MediaError;
use crate::encode::{self, AudioEncoder, VideoEncoder};
use crate::ffmpeg;
use crate::mux::{Muxer, PacketRing, StreamSpec};
use crate::output::{
    AUDIO_QUEUE, AudioChunk, ChannelSink, HEARD_PEAK, MAX_REPLAY_SECONDS, MAX_SOURCE_TRACKS,
    OutputStats, Realign, SavedClip, realign, replay_container, resolve_canvas,
};
use crate::settings::{AudioCodec, Container, RecordingSettings};
use crate::stream::{Entry, NetSpec, NetTarget, share};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select, unbounded};
use estream_audio::{BLOCK, Block, SAMPLE_RATE, TRACKS};
use estream_core::{CanvasId, EngineClock, Rational, SourceId, Timestamp};
use estream_engine::{Engine, VideoFrame};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What an output produces.
pub(crate) enum Kind {
    File(PathBuf),
    Replay,
    Network(NetSpec),
}

/// Everything that decides the encoded video: outputs with equal keys share a session.
#[derive(Clone, Debug, PartialEq)]
struct VideoKey {
    engine: usize,
    canvas: CanvasId,
    encoder: &'static str,
    short_side: Option<u32>,
    step: u32,
    settings: RecordingSettings,
}

impl VideoKey {
    fn new(
        engine: &Engine,
        canvas: CanvasId,
        encoder: &'static str,
        format: estream_engine::FrameFormat,
        s: &RecordingSettings,
    ) -> Self {
        let settings = video_settings(s, encoder);
        Self {
            engine: engine.id(),
            canvas,
            encoder,
            short_side: format.short_side,
            step: format.step,
            settings,
        }
    }
}

/// The part of `s` the video encoder reads, with `encoder` resolved; the rest (paths, audio) may
/// differ. Outputs of one canvas, size and frame rate share an encode when these are equal.
pub fn video_settings(s: &RecordingSettings, encoder: &str) -> RecordingSettings {
    RecordingSettings {
        codec: s.codec,
        encoder: encoder.into(),
        rate_control: s.rate_control,
        bitrate_kbps: s.bitrate_kbps,
        quality: s.quality,
        keyframe_seconds: s.keyframe_seconds,
        preset: s.preset,
        ..RecordingSettings::default()
    }
}

/// A running session as the registry knows it.
struct SessionEntry {
    id: u64,
    key: VideoKey,
    /// The sources this session's source tracks carry (empty: no source tracks).
    sources: Vec<SourceId>,
    control: Sender<Control>,
    users: usize,
    consumer: u64,
    sink_closed: Arc<AtomicBool>,
}

static SESSIONS: Mutex<Vec<SessionEntry>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn sessions() -> std::sync::MutexGuard<'static, Vec<SessionEntry>> {
    SESSIONS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Number of video encoder sessions running, across all outputs.
pub fn encoder_sessions() -> usize {
    sessions().len()
}

/// Number of video encoder sessions running for `engine`'s outputs.
pub fn sessions_of(engine: &Engine) -> usize {
    let id = engine.id();
    sessions().iter().filter(|s| s.key.engine == id).count()
}

/// The longest a leaving output waits for the encoder to pass its last frame.
const LEAVE_WAIT: Duration = Duration::from_secs(3);

type Finished = Result<Vec<usize>, MediaError>;

/// The picture and sound an output takes.
pub(crate) struct Feed {
    /// What the engine renders: a canvas, or a source's own output.
    pub id: CanvasId,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    /// The canvas whose mix it carries.
    pub mix: CanvasId,
    /// Sources with a track of their own.
    pub sources: Vec<(SourceId, String)>,
    /// One source by itself: its own sound comes first, whether or not a scene shows it.
    pub alone: bool,
}

impl Feed {
    /// `canvas` with everything that is heard on it.
    pub(crate) fn canvas(
        engine: &Engine,
        settings: &RecordingSettings,
        kind: &Kind,
    ) -> Result<Self, MediaError> {
        let snapshot = engine.snapshot();
        let canvas = resolve_canvas(engine, settings.canvas)
            .and_then(|id| snapshot.canvas(id))
            .ok_or_else(|| MediaError::Engine("there is no canvas to record".into()))?;
        // Each source the canvas can be heard with gets its own track (not for streams).
        let mut sources = Vec::new();
        if settings.source_tracks && !matches!(kind, Kind::Network(_)) {
            sources = engine.audio_sources_of(canvas.id);
            sources.truncate(MAX_SOURCE_TRACKS);
        }
        Ok(Self {
            id: canvas.id,
            name: canvas.name.clone(),
            width: canvas.width,
            height: canvas.height,
            fps: canvas.fps,
            mix: canvas.id,
            sources,
            alone: false,
        })
    }
}

/// Lets files start with the same moment: each waits until all their encoders run, then starts
/// at the first frame after that.
pub(crate) struct Gate {
    clock: EngineClock,
    waiting: AtomicUsize,
    /// The common start (engine clock), 0 until it is known.
    at: AtomicU64,
    created: Instant,
}

/// The longest a file waits for the others.
const GATE_WAIT: Duration = Duration::from_secs(2);

impl Gate {
    pub(crate) fn new(engine: &Engine, outputs: usize) -> Arc<Self> {
        Arc::new(Self {
            clock: engine.clock(),
            waiting: AtomicUsize::new(outputs),
            at: AtomicU64::new(0),
            created: Instant::now(),
        })
    }

    /// An output is ready, or won't come.
    pub(crate) fn arrive(&self) {
        if self.waiting.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.open();
        }
    }

    /// No frame from now on has been rendered yet, so every file can still start with it.
    fn open(&self) {
        let now = self.clock.now().0.max(1);
        let _ = self
            .at
            .compare_exchange(0, now, Ordering::AcqRel, Ordering::Acquire);
    }

    fn start(&self) -> Option<Timestamp> {
        if self.created.elapsed() > GATE_WAIT {
            self.open();
        }
        Some(self.at.load(Ordering::Acquire))
            .filter(|t| *t > 0)
            .map(Timestamp)
    }
}

/// A new output joining a session.
struct Join {
    id: u64,
    kind: Kind,
    stats: Arc<OutputStats>,
    settings: RecordingSettings,
    canvas_name: String,
    /// Mixed tracks to carry (bit 0 = track 1).
    tracks: u8,
    source_tracks: bool,
    alone: bool,
    gate: Option<Arc<Gate>>,
    done: Sender<Finished>,
}

enum Control {
    Join(Box<Join>),
    /// The output ends at the newest frame encoded so far.
    Leave(u64),
    /// No outputs are left: flush and end.
    Close,
    SaveReplay(u64, Sender<Result<PathBuf, MediaError>>),
    SaveRange {
        id: u64,
        from: Timestamp,
        to: Timestamp,
        path: PathBuf,
        container: Container,
        reply: Sender<Result<SavedClip, MediaError>>,
    },
}

/// One output's handle on its session.
pub(crate) struct Subscription {
    session: u64,
    id: u64,
    control: Sender<Control>,
    done: Option<Receiver<Finished>>,
    pub stats: Arc<OutputStats>,
    pub(crate) started: Instant,
    canvas: CanvasId,
    /// The canvas's count when this output's own began.
    dropped_base: AtomicU64,
    /// Its first frame is encoded. Frames before that, while the encoder opened, weren't lost.
    counting: AtomicBool,
    left: bool,
}

impl Subscription {
    /// Joins a session with matching settings, or starts one.
    pub(crate) fn start(
        engine: &Engine,
        settings: &RecordingSettings,
        kind: Kind,
    ) -> Result<Self, MediaError> {
        let canvas = Feed::canvas(engine, settings, &kind)?;
        Self::start_feed(engine, canvas, settings, kind, None)
    }

    /// The same for `canvas`, or a source by itself. With `gate` the output starts together with
    /// the others that have it.
    pub(crate) fn start_feed(
        engine: &Engine,
        canvas: Feed,
        settings: &RecordingSettings,
        kind: Kind,
        gate: Option<Arc<Gate>>,
    ) -> Result<Self, MediaError> {
        crate::init();
        // Half fps keeps every other canvas frame, so frames stay on the engine clock.
        let format = settings.size.format(settings.half_fps, canvas.fps.as_f64());
        let fps = if format.step == 2 {
            Rational::new(canvas.fps.num, canvas.fps.den.saturating_mul(2))
        } else {
            canvas.fps
        };
        // Pick the encoder up front so problems are reported immediately.
        let encoder = encode::choose(settings)?;
        let stats = Arc::new(OutputStats::default());
        if let Ok(mut e) = stats.encoder.lock() {
            *e = encoder.label.to_owned();
        }
        let sources = canvas.sources;
        let wants_sources = !sources.is_empty();
        let source_ids: Vec<SourceId> = sources.iter().map(|(id, _)| *id).collect();
        let key = VideoKey::new(engine, canvas.id, encoder.name, format, settings);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (done_tx, done) = bounded(1);
        let mut join = Box::new(Join {
            id,
            kind,
            stats: stats.clone(),
            settings: settings.clone(),
            canvas_name: canvas.name.clone(),
            tracks: settings.tracks,
            source_tracks: wants_sources,
            alone: canvas.alone,
            gate,
            done: done_tx,
        });
        let dropped_base = engine
            .canvas_output(canvas.id)
            .map_or(0, |o| o.stats.encoder_dropped.load(Ordering::Relaxed));
        let subscription = |session, control| Self {
            session,
            id,
            control,
            done: Some(done),
            stats,
            started: Instant::now(),
            canvas: canvas.id,
            dropped_base: AtomicU64::new(dropped_base),
            counting: AtomicBool::new(false),
            left: false,
        };

        let mut list = sessions();
        if let Some(i) = list
            .iter()
            .position(|e| e.key == key && (!wants_sources || e.sources == source_ids))
        {
            match list[i].control.send(Control::Join(join)) {
                Ok(()) => {
                    list[i].users += 1;
                    tracing::info!(session = list[i].id, "output joined a running encoder");
                    let (session, control) = (list[i].id, list[i].control.clone());
                    return Ok(subscription(session, control));
                }
                Err(e) => {
                    // The session's thread has ended (it failed): start a new one.
                    let Control::Join(j) = e.into_inner() else {
                        unreachable!()
                    };
                    join = j;
                    list.remove(i);
                }
            }
        }

        let session = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (pool_return, pool) = bounded::<Vec<Block>>(AUDIO_QUEUE + 4);
        if !sources.is_empty() {
            for _ in 0..AUDIO_QUEUE + 4 {
                let _ = pool_return.try_send(vec![Block::SILENT; sources.len()]);
            }
        }
        let (video_tx, video_rx) = bounded::<VideoFrame>(8);
        let (audio_tx, audio_rx) = bounded::<AudioChunk>(AUDIO_QUEUE);
        let (control_tx, control_rx) = unbounded::<Control>();
        let sink_closed = Arc::new(AtomicBool::new(false));
        // Hardware encoders on the compositing GPU ask for frames on the GPU (the engine sends
        // CPU frames if it can't). One on another GPU gets CPU frames at output size.
        let on_gpu = engine
            .gpu()
            .is_some_and(|g| encode::takes_gpu_frames_from(encoder.name, g.info.vendor));
        if encode::takes_gpu_frames(encoder.name) && !on_gpu {
            tracing::info!(
                encoder = encoder.name,
                "the encoder is on another GPU: frames go through system memory"
            );
        }
        let (consumer, gpu_frames) = engine
            .video_tap()
            .add_consumer(canvas.id, video_tx, on_gpu, format);
        let (w, h) = format.size(canvas.width, canvas.height);
        if (w, h) != (canvas.width, canvas.height) || format.step == 2 {
            tracing::info!(
                width = w,
                height = h,
                fps = fps.num as f64 / fps.den.max(1) as f64,
                "output scaled from the canvas"
            );
        }
        // The mix of this output's canvas: only what that canvas shows.
        engine.add_track_sink(
            canvas.mix,
            Box::new(ChannelSink {
                tx: audio_tx,
                closed: sink_closed.clone(),
                sources: source_ids.clone(),
                hidden: canvas.alone,
                pool,
                pool_return: pool_return.clone(),
                pending: None,
            }),
        );
        let _ = control_tx.send(Control::Join(join));
        let run = Run {
            encoder_name: encoder.name,
            encoder_label: encoder.label,
            video_settings: settings.clone(),
            fps,
            gpu_frames,
            video_rx,
            audio_rx,
            control_rx,
            source_names: sources.into_iter().map(|(_, name)| name).collect(),
            pool_return,
        };
        let spawned = std::thread::Builder::new()
            .name("estream-encoder".into())
            .spawn(move || Session::new(run).run());
        if let Err(e) = spawned {
            engine.remove_video_consumer(consumer);
            sink_closed.store(true, Ordering::Release);
            return Err(MediaError::Io(e.to_string()));
        }
        tracing::info!(
            session,
            encoder = encoder.name,
            canvas = %canvas.name,
            width = w,
            height = h,
            fps = fps.num as f64 / fps.den.max(1) as f64,
            preset = ?settings.preset,
            rate_control = ?settings.rate_control,
            kbps = settings.bitrate_kbps,
            "encoder session started"
        );
        list.push(SessionEntry {
            id: session,
            key,
            sources: source_ids,
            control: control_tx.clone(),
            users: 1,
            consumer,
            sink_closed,
        });
        Ok(subscription(session, control_tx))
    }

    /// The session this output's packets come from.
    pub(crate) fn session(&self) -> u64 {
        self.session
    }

    pub(crate) fn update_dropped(&self, engine: &Engine) {
        if let Some(out) = engine.canvas_output(self.canvas) {
            let total = out.stats.encoder_dropped.load(Ordering::Relaxed);
            if !self.counting.load(Ordering::Relaxed) {
                self.dropped_base.store(total, Ordering::Relaxed);
                let encoded = self.stats.frames.load(Ordering::Relaxed) > 0;
                self.counting.store(encoded, Ordering::Relaxed);
            }
            let base = self.dropped_base.load(Ordering::Relaxed);
            self.stats
                .dropped
                .store(total.saturating_sub(base), Ordering::Relaxed);
        }
    }

    /// Leaves the session; the output finishes on the session's thread. The session ends
    /// (and disconnects from the engine) when its last output leaves.
    pub(crate) fn detach(&mut self, engine: &Engine) {
        if std::mem::replace(&mut self.left, true) {
            return;
        }
        // Never asked before: everything since the start counts.
        self.counting.store(true, Ordering::Relaxed);
        self.update_dropped(engine);
        let _ = self.control.send(Control::Leave(self.id));
        let mut list = sessions();
        if let Some(i) = list.iter().position(|e| e.id == self.session) {
            list[i].users = list[i].users.saturating_sub(1);
            if list[i].users == 0 {
                let entry = list.remove(i);
                engine.remove_video_consumer(entry.consumer);
                entry.sink_closed.store(true, Ordering::Release);
                let _ = entry.control.send(Control::Close);
                tracing::info!(session = entry.id, "encoder session ending");
            }
        }
    }

    /// Waits until the output is finished. Returns the file's stream indexes of source
    /// tracks whose source was never heard.
    pub(crate) fn join(mut self) -> Finished {
        match self.done.take().map(|d| d.recv()) {
            Some(Ok(result)) => result,
            _ => Err(MediaError::Engine(
                self.stats
                    .error
                    .lock()
                    .ok()
                    .and_then(|e| e.clone())
                    .unwrap_or_else(|| "the encoder stopped".into()),
            )),
        }
    }

    pub(crate) fn stop(mut self, engine: &Engine) -> Finished {
        self.detach(engine);
        self.join()
    }

    /// Leaves without waiting for the output to finish.
    pub(crate) fn stop_in_background(mut self, engine: &Engine) {
        self.detach(engine);
        let spawned = std::thread::Builder::new()
            .name("estream-output-stop".into())
            .spawn(move || {
                if let Err(e) = self.join() {
                    tracing::warn!(error = %e, "output stopped with an error");
                }
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "couldn't spawn the output stop thread");
        }
    }

    pub(crate) fn save_replay(&self) -> Receiver<Result<PathBuf, MediaError>> {
        let (reply, rx) = bounded(1);
        if self
            .control
            .send(Control::SaveReplay(self.id, reply.clone()))
            .is_err()
        {
            let _ = reply.send(Err(MediaError::Engine("replay buffer stopped".into())));
        }
        rx
    }

    pub(crate) fn save_range(
        &self,
        from: Timestamp,
        to: Timestamp,
        path: PathBuf,
        container: Container,
    ) -> Receiver<Result<SavedClip, MediaError>> {
        let (reply, rx) = bounded(1);
        let request = Control::SaveRange {
            id: self.id,
            from,
            to,
            path,
            container,
            reply: reply.clone(),
        };
        if self.control.send(request).is_err() {
            let _ = reply.send(Err(MediaError::Engine("replay buffer stopped".into())));
        }
        rx
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // An output dropped without stopping still leaves its session (without an engine to
        // disconnect from, the session's frames stop once its channel closes).
        if !self.left {
            let _ = self.control.send(Control::Leave(self.id));
            let mut list = sessions();
            if let Some(i) = list.iter().position(|e| e.id == self.session) {
                list[i].users = list[i].users.saturating_sub(1);
                if list[i].users == 0 {
                    let entry = list.remove(i);
                    entry.sink_closed.store(true, Ordering::Release);
                    let _ = entry.control.send(Control::Close);
                }
            }
        }
    }
}

/// What the session's thread starts with.
struct Run {
    encoder_name: &'static str,
    encoder_label: &'static str,
    /// The first output's settings: every output of the session has the same video settings.
    video_settings: RecordingSettings,
    fps: Rational,
    /// Set while the session asks the engine for GPU frames; cleared to fall back. Only
    /// Windows has GPU frames, so only it reads this.
    #[cfg_attr(not(windows), allow(dead_code))]
    gpu_frames: Arc<AtomicBool>,
    video_rx: Receiver<VideoFrame>,
    audio_rx: Receiver<AudioChunk>,
    control_rx: Receiver<Control>,
    source_names: Vec<String>,
    /// Hands source-block buffers back to the mixer's sink.
    pool_return: Sender<Vec<Block>>,
}

/// What an audio encoder encodes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    Track(usize),
    Source(usize),
}

struct AudioSlot {
    codec: AudioCodec,
    bitrate: u32,
    input: Input,
    /// `None` once no output uses it.
    encoder: Option<AudioEncoder>,
    users: usize,
}

/// Where an output's packets go.
enum Target {
    File(FileWriter),
    Replay(PacketRing),
    Network(NetTarget),
}

enum Phase {
    /// Waiting for the video encoder to open (its parameters are needed for the file header).
    Pending(Box<Join>),
    /// Waiting for the files it starts together with; whether they know that it is ready.
    Held(Arc<Gate>, bool),
    /// Waiting for a keyframe at or after this frame.
    Waiting(i64),
    /// Started at the keyframe of frame `video`; audio sample `audio` is its time zero.
    Running {
        video: i64,
        audio: i64,
        t0: Timestamp,
    },
}

struct Output {
    id: u64,
    phase: Phase,
    target: Option<Target>,
    stats: Arc<OutputStats>,
    /// Audio slot of each of the output's audio streams (stream `k + 1`).
    audio: Vec<usize>,
    /// The file's stream index of the first source track.
    first_source: usize,
    /// Per source track: whether its source was heard while the output ran.
    ever_heard: Vec<bool>,
    time_bases: Vec<ffmpeg::Rational>,
    /// The last frame this output takes, once it is leaving.
    stop_at: Option<i64>,
    /// When it was asked to leave (it finishes after a few seconds at most).
    leaving: Option<Instant>,
    settings: RecordingSettings,
    canvas_name: String,
    /// Stops this output's stream sender.
    net_stop: Arc<AtomicBool>,
    done: Option<Sender<Finished>>,
}

struct Session {
    run: Run,
    video: Option<VideoEncoder>,
    /// GPU frames were refused: skip them until CPU frames arrive.
    wait_cpu: bool,
    gpu: bool,
    t0: Option<Timestamp>,
    ns_per_frame: f64,
    last_pts: i64,
    audio: Vec<AudioSlot>,
    /// The next audio sample every running audio encoder expects.
    clock: Option<i64>,
    outputs: Vec<Output>,
    force_key: bool,
    failed: Option<String>,
}

impl Session {
    fn new(run: Run) -> Self {
        let ns_per_frame = 1e9 * run.fps.den as f64 / run.fps.num as f64;
        Self {
            run,
            video: None,
            wait_cpu: false,
            gpu: false,
            t0: None,
            ns_per_frame,
            last_pts: -1,
            audio: Vec::new(),
            clock: None,
            outputs: Vec::new(),
            force_key: false,
            failed: None,
        }
    }

    fn run(mut self) {
        if let Err(e) = self.serve() {
            tracing::error!(error = %e, "encoder failed");
            self.failed = Some(e.to_string());
        }
        // Whatever ended the session, finish every output (with the error, if any).
        for o in std::mem::take(&mut self.outputs) {
            self.finish(o);
        }
    }

    fn serve(&mut self) -> Result<(), MediaError> {
        loop {
            let video_rx = self.run.video_rx.clone();
            let audio_rx = self.run.audio_rx.clone();
            let control_rx = self.run.control_rx.clone();
            select! {
                recv(video_rx) -> f => if let Ok(f) = f { self.video(f)?; },
                recv(audio_rx) -> a => if let Ok(a) = a { self.audio_chunk(a)?; },
                recv(control_rx) -> c => match c {
                    Ok(Control::Join(j)) => self.join(j)?,
                    Ok(Control::Leave(id)) => {
                        self.drain()?;
                        self.leave(id);
                    }
                    Ok(Control::Close) | Err(_) => {
                        self.drain()?;
                        return self.close();
                    }
                    Ok(Control::SaveReplay(id, reply)) => self.save(id, reply),
                    Ok(Control::SaveRange { id, from, to, path, container, reply }) => {
                        self.save_range(id, from, to, path, container, reply);
                    }
                },
                default(Duration::from_millis(100)) => {},
            }
            self.finish_done();
        }
    }

    /// Encodes what is already queued, so an output's end isn't cut.
    fn drain(&mut self) -> Result<(), MediaError> {
        while let Ok(f) = self.run.video_rx.try_recv() {
            self.video(f)?;
        }
        while let Ok(a) = self.run.audio_rx.try_recv() {
            self.audio_chunk(a)?;
        }
        Ok(())
    }

    /// Flushes the encoders into the remaining outputs and finishes them.
    fn close(&mut self) -> Result<(), MediaError> {
        if let Some(mut video) = self.video.take() {
            video.finish(&mut |p| self.route_video(p))?;
        }
        for i in 0..self.audio.len() {
            if let Some(mut enc) = self.audio[i].encoder.take() {
                enc.finish(&mut |p| self.route_audio(i, p))?;
            }
        }
        Ok(())
    }

    fn join(&mut self, join: Box<Join>) -> Result<(), MediaError> {
        let stats = join.stats.clone();
        let mut audio = Vec::new();
        let tracks: Vec<usize> = (0..TRACKS)
            .filter(|t| join.tracks & (1 << t) != 0)
            .collect();
        let sources = if join.source_tracks {
            self.run.source_names.len()
        } else {
            0
        };
        let mut inputs: Vec<Input> = tracks.iter().map(|&t| Input::Track(t)).collect();
        // A source by itself: players play its own sound, the first track.
        let at = if join.alone { 0 } else { inputs.len() };
        inputs.splice(at..at, (0..sources).map(Input::Source));
        for input in inputs {
            audio.push(self.audio_slot(
                join.settings.audio_codec,
                join.settings.audio_bitrate_kbps,
                input,
            )?);
        }
        if let Ok(mut e) = stats.encoder.lock() {
            *e = self.run.encoder_label.to_owned();
        }
        stats.gpu_frames.store(self.gpu, Ordering::Relaxed);
        let output = Output {
            id: join.id,
            target: None,
            stats,
            audio,
            first_source: 1 + at,
            ever_heard: vec![false; sources],
            time_bases: Vec::new(),
            stop_at: None,
            leaving: None,
            settings: join.settings.clone(),
            canvas_name: join.canvas_name.clone(),
            net_stop: Arc::new(AtomicBool::new(false)),
            done: Some(join.done.clone()),
            phase: Phase::Pending(join),
        };
        self.outputs.push(output);
        if self.video.is_some() {
            self.start_pending();
        }
        Ok(())
    }

    /// The audio encoder for `input` at `codec` and `bitrate`, opening one if needed.
    fn audio_slot(
        &mut self,
        codec: AudioCodec,
        bitrate: u32,
        input: Input,
    ) -> Result<usize, MediaError> {
        if let Some(i) = self.audio.iter().position(|s| {
            s.codec == codec && s.bitrate == bitrate && s.input == input && s.encoder.is_some()
        }) {
            self.audio[i].users += 1;
            return Ok(i);
        }
        let mut encoder = AudioEncoder::open(codec, bitrate)?;
        if let Some(at) = self.clock {
            encoder.set_start(at);
        }
        let slot = AudioSlot {
            codec,
            bitrate,
            input,
            encoder: Some(encoder),
            users: 1,
        };
        match self.audio.iter().position(|s| s.encoder.is_none()) {
            Some(i) => {
                self.audio[i] = slot;
                Ok(i)
            }
            None => {
                self.audio.push(slot);
                Ok(self.audio.len() - 1)
            }
        }
    }

    /// Creates the targets of outputs that waited for the video encoder.
    fn start_pending(&mut self) {
        let Some(video) = &self.video else {
            return;
        };
        let video_spec = StreamSpec::new(video.parameters(), video.time_base, true);
        let from = self.last_pts + 1;
        let mut started = false;
        for o in &mut self.outputs {
            if !matches!(o.phase, Phase::Pending(_)) {
                continue;
            }
            let Phase::Pending(join) = std::mem::replace(&mut o.phase, Phase::Waiting(from)) else {
                unreachable!()
            };
            let mut specs = vec![video_spec.clone()];
            for (k, &slot) in o.audio.iter().enumerate() {
                let s = &self.audio[slot];
                let Some(enc) = &s.encoder else { continue };
                let spec = StreamSpec::new(enc.parameters(), enc.time_base, false);
                specs.push(match s.input {
                    Input::Track(_) if join.alone => spec.named("Full mix"),
                    Input::Track(t) => spec.named(format!("Track {}", t + 1)),
                    Input::Source(i) => StreamSpec {
                        source_track: !join.alone,
                        ..spec.named(self.run.source_names[i].clone())
                    },
                });
                debug_assert_eq!(specs.len(), k + 2);
            }
            o.time_bases = specs.iter().map(|s| s.time_base).collect();
            if let Some(gate) = &join.gate {
                o.phase = Phase::Held(gate.clone(), false);
            }
            let target = match join.kind {
                Kind::Replay => Ok(Target::Replay(PacketRing::new(
                    specs,
                    o.settings.replay_seconds.clamp(5, MAX_REPLAY_SECONDS) as f64,
                ))),
                Kind::File(path) => {
                    FileWriter::start(path, o.settings.container, specs, &o.stats).map(Target::File)
                }
                Kind::Network(spec) => {
                    NetTarget::start(spec, specs, o.net_stop.clone()).map(Target::Network)
                }
            };
            match target {
                Ok(t) => {
                    o.target = Some(t);
                    started = true;
                }
                Err(e) => {
                    tracing::error!(error = %e, "output failed to start");
                    set_error(&o.stats, &e.to_string());
                    o.stop_at = Some(-1);
                }
            }
        }
        // Outputs joining a running encoder start on a keyframe made for them.
        if started && self.last_pts >= 0 {
            self.force_key = true;
        }
    }

    fn video(&mut self, frame: VideoFrame) -> Result<(), MediaError> {
        if self.video.is_none() {
            if self.wait_cpu && frame.gpu.is_some() {
                return Ok(());
            }
            if !self.open_video(&frame)? {
                return Ok(());
            }
            // The first encoded frame fixes time zero.
            self.t0 = Some(frame.timestamp);
            self.start_pending();
        }
        let Some(t0) = self.t0 else { return Ok(()) };
        let pts =
            (frame.timestamp.0.saturating_sub(t0.0) as f64 / self.ns_per_frame).round() as i64;
        if pts <= self.last_pts {
            return Ok(()); // keep frame timestamps strictly increasing
        }
        self.last_pts = pts;
        // A (re)connecting destination asks for a keyframe; clear every request.
        let mut force_key = std::mem::take(&mut self.force_key);
        for o in &mut self.outputs {
            if let Phase::Held(gate, ready) = &mut o.phase {
                if !std::mem::replace(ready, true) {
                    gate.arrive();
                }
                if gate.start().is_some_and(|t| frame.timestamp >= t) {
                    o.phase = Phase::Waiting(pts);
                    force_key = true;
                }
            }
            if let Some(Target::Network(n)) = &o.target {
                force_key |= n.force_key.swap(false, Ordering::AcqRel);
            }
        }
        let Some(mut video) = self.video.take() else {
            return Ok(());
        };
        let result = video.encode(&frame, pts, force_key, &mut |p| self.route_video(p));
        self.video = Some(video);
        result
    }

    /// Opens the video encoder for `frame`. GPU frames the encoder can't take switch the
    /// session to CPU frames (before anything is written); returns false until one arrives.
    fn open_video(&mut self, frame: &VideoFrame) -> Result<bool, MediaError> {
        let r = &self.run;
        #[cfg(windows)]
        if let Some(g) = &frame.gpu {
            match VideoEncoder::open_gpu(
                r.encoder_name,
                frame.width,
                frame.height,
                r.fps,
                &r.video_settings,
                g,
            ) {
                Ok(enc) => {
                    tracing::info!(encoder = r.encoder_name, "encoder takes frames on the GPU");
                    self.video = Some(enc);
                    self.gpu = true;
                    for o in &self.outputs {
                        o.stats.gpu_frames.store(true, Ordering::Relaxed);
                    }
                    return Ok(true);
                }
                Err(e) => {
                    tracing::warn!(encoder = r.encoder_name, error = %e, "GPU frames not accepted; using CPU frames");
                    r.gpu_frames.store(false, Ordering::Relaxed);
                    self.wait_cpu = true;
                    return Ok(false);
                }
            }
        }
        if frame.gpu.is_some() {
            return Ok(false);
        }
        self.video = Some(VideoEncoder::open(
            r.encoder_name,
            frame.width,
            frame.height,
            r.fps,
            &r.video_settings,
        )?);
        Ok(true)
    }

    fn route_video(&mut self, packet: ffmpeg::Packet) {
        let pts = packet.pts().or(packet.dts()).unwrap_or(0);
        let dts = packet.dts().unwrap_or(pts);
        let key = packet.is_key();
        let audio_at =
            |frame: i64, ns: f64| (frame as f64 * ns * SAMPLE_RATE as f64 / 1e9).round() as i64;
        let ns = self.ns_per_frame;
        let t0 = self.t0.unwrap_or_default();
        for o in &mut self.outputs {
            if o.target.is_none() {
                continue;
            }
            if let Phase::Waiting(from) = o.phase
                && key
                && pts >= from
                && o.stop_at.is_none_or(|s| pts <= s)
            {
                o.phase = Phase::Running {
                    video: pts,
                    audio: audio_at(pts, ns),
                    t0: Timestamp(t0.0 + (pts as f64 * ns) as u64),
                };
            }
            let Phase::Running { video: v0, .. } = o.phase else {
                continue;
            };
            if pts < v0 || o.stop_at.is_some_and(|s| pts > s) {
                continue;
            }
            let mut p = share(&packet);
            p.set_pts(p.pts().map(|v| v - v0));
            p.set_dts(p.dts().map(|v| v - v0));
            o.write(0, p);
            o.stats.frames.fetch_add(1, Ordering::Relaxed);
        }
        // A leaving output is complete once decoding has passed its last frame: every packet
        // of frames up to it has a decode time at or before it.
        for o in &mut self.outputs {
            if let Some(stop) = o.stop_at
                && dts > stop
            {
                o.stop_at = Some(-1);
            }
        }
    }

    fn route_audio(&mut self, slot: usize, packet: ffmpeg::Packet) {
        let pts = packet.pts().or(packet.dts()).unwrap_or(0);
        let ns = self.ns_per_frame;
        for o in &mut self.outputs {
            let Phase::Running { audio: a0, .. } = o.phase else {
                continue;
            };
            let Some(k) = o.audio.iter().position(|&s| s == slot) else {
                continue;
            };
            let end = o
                .stop_at
                .map(|s| ((s + 1) as f64 * ns * SAMPLE_RATE as f64 / 1e9) as i64);
            if pts < a0 || end.is_some_and(|e| pts >= e) {
                continue;
            }
            let mut p = share(&packet);
            p.set_pts(p.pts().map(|v| v - a0));
            p.set_dts(p.dts().map(|v| v - a0));
            o.write(k + 1, p);
        }
    }

    fn audio_chunk(&mut self, mut chunk: AudioChunk) -> Result<(), MediaError> {
        let sources = chunk.sources.take();
        let result = self.audio_blocks(&chunk, sources.as_deref());
        if let Some(buffer) = sources {
            let _ = self.run.pool_return.try_send(buffer);
        }
        result
    }

    fn audio_blocks(
        &mut self,
        chunk: &AudioChunk,
        sources: Option<&[Block]>,
    ) -> Result<(), MediaError> {
        let Some(t0) = self.t0 else { return Ok(()) };
        if chunk.timestamp < t0 {
            return Ok(());
        }
        let at = ((chunk.timestamp.0 - t0.0) as f64 * SAMPLE_RATE as f64 / 1e9).round() as i64;
        let clock = match self.clock {
            Some(c) => c,
            None => {
                for s in &mut self.audio {
                    if let Some(e) = &mut s.encoder {
                        e.set_start(at);
                    }
                }
                at
            }
        };
        // Audio positions count samples, so audio that never arrived (a stalled mixer, a full
        // queue) would pull everything after it early and the stream drifts out of sync.
        // Keep audio on the clock: gaps become silence, stale blocks are dropped.
        let pad = match realign(at, clock) {
            Realign::Drop => return Ok(()),
            Realign::Pad(n) => {
                let ms = n as u64 * 1000 / SAMPLE_RATE as u64;
                for o in &self.outputs {
                    if matches!(o.phase, Phase::Running { .. }) {
                        o.stats.audio_gap_ms.fetch_add(ms, Ordering::Relaxed);
                    }
                }
                n
            }
            Realign::Keep => 0,
        };
        self.clock = Some(clock + pad as i64 + BLOCK as i64);
        for i in 0..self.audio.len() {
            let Some(mut enc) = self.audio[i].encoder.take() else {
                continue;
            };
            let block = match self.audio[i].input {
                Input::Track(t) => &chunk.tracks[t],
                Input::Source(s) => sources.and_then(|b| b.get(s)).unwrap_or(&Block::SILENT),
            };
            let mut result = Ok(());
            if pad > 0 {
                result = enc.pad_silence(pad, &mut |p| self.route_audio(i, p));
            }
            if result.is_ok() {
                result = enc.push(block, &mut |p| self.route_audio(i, p));
            }
            self.audio[i].encoder = Some(enc);
            result?;
        }
        // Note when each source was heard, so silent source tracks can be left out.
        if let Some(sources) = sources {
            let next = clock + pad as i64 + BLOCK as i64;
            for (i, block) in sources.iter().enumerate() {
                if !block.peak().iter().any(|p| *p > HEARD_PEAK) {
                    continue;
                }
                for o in &mut self.outputs {
                    let Phase::Running { audio: a0, .. } = o.phase else {
                        continue;
                    };
                    let Some(h) = o.ever_heard.get_mut(i) else {
                        continue;
                    };
                    *h = true;
                    if let Some(Target::Replay(ring)) = &mut o.target {
                        let at = (next - a0) as f64 / SAMPLE_RATE as f64;
                        let from = at - BLOCK as f64 / SAMPLE_RATE as f64;
                        ring.mark_heard(o.first_source + i, from, at);
                    }
                }
            }
        }
        Ok(())
    }

    fn leave(&mut self, id: u64) {
        let last = self.last_pts;
        if let Some(o) = self.outputs.iter_mut().find(|o| o.id == id) {
            o.leaving = Some(Instant::now());
            o.stop_at = Some(match o.phase {
                // It never started: nothing more to write.
                Phase::Running { video, .. } if last >= video => last,
                _ => -1,
            });
        }
    }

    /// Finishes outputs that have everything they need.
    fn finish_done(&mut self) {
        let mut i = 0;
        while i < self.outputs.len() {
            let o = &self.outputs[i];
            if o.stop_at == Some(-1) || o.leaving.is_some_and(|t| t.elapsed() > LEAVE_WAIT) {
                let o = self.outputs.remove(i);
                self.finish(o);
            } else {
                i += 1;
            }
        }
    }

    /// Releases an output's audio encoders and finishes its target on a helper thread.
    fn finish(&mut self, mut o: Output) {
        for &slot in &o.audio {
            if let Some(s) = self.audio.get_mut(slot) {
                s.users = s.users.saturating_sub(1);
                if s.users == 0 {
                    s.encoder = None;
                }
            }
        }
        let failed = self.failed.clone();
        if let Some(e) = &failed {
            set_error(&o.stats, e);
        }
        let first_source = o.first_source;
        let silent: Vec<usize> = o
            .ever_heard
            .iter()
            .enumerate()
            .filter(|(_, heard)| !**heard)
            .map(|(i, _)| first_source + i)
            .collect();
        let target = o.target.take();
        let done = o.done.take();
        let stats = o.stats.clone();
        o.net_stop.store(true, Ordering::Release);
        let finish = move || {
            let mut result = match target {
                Some(Target::File(f)) => f.finish(),
                Some(Target::Network(n)) => {
                    n.finish();
                    Ok(())
                }
                _ => Ok(()),
            };
            if let Some(e) = failed {
                result = Err(MediaError::Engine(e));
            }
            if let Err(e) = &result {
                set_error(&stats, &e.to_string());
            }
            if let Some(done) = done {
                let _ = done.send(result.map(|()| silent));
            }
        };
        let spawned = std::thread::Builder::new()
            .name("estream-output-finish".into())
            .spawn(finish);
        if let Err(e) = spawned {
            tracing::error!(error = %e, "couldn't spawn the output finish thread");
        }
    }

    fn save(&mut self, id: u64, reply: Sender<Result<PathBuf, MediaError>>) {
        let Some(o) = self.outputs.iter().find(|o| o.id == id) else {
            let _ = reply.send(Err(MediaError::Io("not a replay buffer".into())));
            return;
        };
        let Some(Target::Replay(ring)) = &o.target else {
            let _ = reply.send(Err(MediaError::Io(
                "the replay buffer has no video yet".into(),
            )));
            return;
        };
        let ring = ring.snapshot();
        let container = replay_container(&o.settings);
        let path = o.settings.next_path(&o.canvas_name, " Replay", container);
        spawn_save(move || {
            let _ = reply.send(ring.save(&path, container).map(|_| path));
        });
    }

    fn save_range(
        &mut self,
        id: u64,
        from: Timestamp,
        to: Timestamp,
        path: PathBuf,
        container: Container,
        reply: Sender<Result<SavedClip, MediaError>>,
    ) {
        let found = self.outputs.iter().find(|o| o.id == id);
        let (ring, t0) = match found.map(|o| (&o.target, &o.phase)) {
            Some((Some(Target::Replay(ring)), Phase::Running { t0, .. })) => (ring.snapshot(), *t0),
            Some(_) => {
                let _ = reply.send(Err(MediaError::Io(
                    "the replay buffer has no video yet".into(),
                )));
                return;
            }
            None => {
                let _ = reply.send(Err(MediaError::Io("not a replay buffer".into())));
                return;
            }
        };
        spawn_save(move || {
            // The ring's clock is seconds since this output's first frame.
            let secs = |t: Timestamp| (t.0 as f64 - t0.0 as f64) / 1e9;
            let at = |s: f64| Timestamp((t0.0 as f64 + s * 1e9).max(0.0) as u64);
            let result =
                ring.save_range(secs(from), secs(to), &path, container)
                    .map(|(start, end)| SavedClip {
                        path,
                        start: at(start),
                        end: at(end),
                    });
            let _ = reply.send(result);
        });
    }
}

/// Writes a replay file on its own thread, so encoding goes on meanwhile.
fn spawn_save(save: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new()
        .name("estream-replay-save".into())
        .spawn(save)
    {
        tracing::error!(error = %e, "couldn't spawn the replay save thread");
    }
}

fn set_error(stats: &OutputStats, error: &str) {
    if let Ok(mut slot) = stats.error.lock() {
        slot.get_or_insert_with(|| error.to_owned());
    }
}

impl Output {
    fn write(&mut self, stream: usize, packet: ffmpeg::Packet) {
        match &mut self.target {
            Some(Target::File(f)) => f.push(stream, packet),
            Some(Target::Replay(ring)) => {
                ring.push(stream, packet);
                self.stats.bytes.store(ring.bytes, Ordering::Relaxed);
            }
            Some(Target::Network(net)) => {
                let tb = self
                    .time_bases
                    .get(stream)
                    .copied()
                    .unwrap_or(ffmpeg::Rational(1, 1));
                let time = packet.pts().or(packet.dts()).unwrap_or(0) as f64 * tb.0 as f64
                    / tb.1.max(1) as f64;
                net.queue.push(Entry {
                    stream,
                    video: stream == 0,
                    key: packet.is_key(),
                    time,
                    payload: packet,
                });
            }
            None => {}
        }
    }
}

/// Packets queued for a file's writer thread: about ten seconds at 60 fps with a few tracks.
const FILE_QUEUE: usize = 2048;

/// A file written on its own thread.
struct FileWriter {
    tx: Sender<(usize, ffmpeg::Packet)>,
    thread: std::thread::JoinHandle<Result<(), MediaError>>,
    /// The queue overflowed: video resumes at the next keyframe.
    skipping: bool,
}

impl FileWriter {
    fn start(
        path: PathBuf,
        container: Container,
        specs: Vec<StreamSpec>,
        stats: &Arc<OutputStats>,
    ) -> Result<Self, MediaError> {
        let (tx, rx) = bounded::<(usize, ffmpeg::Packet)>(FILE_QUEUE);
        let stats = stats.clone();
        let thread = std::thread::Builder::new()
            .name("estream-file-writer".into())
            .spawn(move || {
                let mut muxer = Muxer::create(&path, container, &specs)?;
                let mut error = None;
                for (stream, packet) in rx {
                    if error.is_some() {
                        continue; // keep draining so the encoder never waits on a failed file
                    }
                    match muxer.write(stream, packet) {
                        Ok(()) => stats.bytes.store(muxer.bytes, Ordering::Relaxed),
                        Err(e) => {
                            tracing::error!(error = %e, path = %path.display(), "writing failed");
                            set_error(&stats, &e.to_string());
                            error = Some(e);
                        }
                    }
                }
                match error {
                    Some(e) => Err(e),
                    None => muxer.finish(),
                }
            })
            .map_err(|e| MediaError::Io(e.to_string()))?;
        Ok(Self {
            tx,
            thread,
            skipping: false,
        })
    }

    fn push(&mut self, stream: usize, packet: ffmpeg::Packet) {
        if self.skipping {
            if stream != 0 || !packet.is_key() {
                return;
            }
            self.skipping = false;
            tracing::warn!("the disk caught up; recording resumes at a keyframe");
        }
        match self.tx.try_send((stream, packet)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                tracing::warn!("the disk can't keep up: skipping to the next keyframe");
                self.skipping = true;
            }
            Err(TrySendError::Disconnected(_)) => {}
        }
    }

    fn finish(self) -> Result<(), MediaError> {
        drop(self.tx);
        match self.thread.join() {
            Ok(result) => result,
            Err(_) => Err(MediaError::Io("the file writer panicked".into())),
        }
    }
}
