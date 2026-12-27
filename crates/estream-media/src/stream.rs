//! Live streaming transport: a send queue that absorbs network stalls (dropping video at
//! keyframe boundaries) and a sender thread that owns the connection and reconnects.

use crate::MediaError;
use crate::failure::{self, Failure};
use crate::ffmpeg::{self, Dictionary};
use crate::mux::StreamSpec;
use crate::settings::{Protocol, StreamSettings, redact};
use std::collections::VecDeque;
use std::ffi::{CString, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// After Stop, in-flight network calls get this long to flush before they are aborted.
const STOP_GRACE: Duration = Duration::from_millis(1000);
/// Socket read/write timeout for dead peers (microseconds).
const RW_TIMEOUT_US: &str = "10000000";

/// The socket's send buffer for a stream of `kbps`: about a second of it. The system's own
/// 64 KB is all that can be on its way at once, so a server 230 ms away got 2.3 Mb/s at most
/// however fast the connection. More than a second would hide real congestion from the queue.
fn send_buffer_bytes(kbps: u32) -> u32 {
    kbps.saturating_mul(1000 / 8)
        .clamp(256 * 1024, 8 * 1024 * 1024)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamState {
    Connecting,
    Live,
    /// Waiting to retry; see [`NetworkStats::attempt`].
    Reconnecting,
    Stopped,
}

impl StreamState {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => StreamState::Live,
            2 => StreamState::Reconnecting,
            3 => StreamState::Stopped,
            _ => StreamState::Connecting,
        }
    }
}

/// Live statistics of one streaming destination.
#[derive(Debug, Default)]
pub struct DestinationStats {
    pub name: String,
    /// Destination URL with secrets removed.
    pub destination: String,
    /// Bytes actually sent.
    pub bytes: AtomicU64,
    pub network: NetworkStats,
    /// Set when the destination gave up (or could not start).
    pub error: Mutex<Option<String>>,
}

impl DestinationStats {
    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|e| e.clone())
    }

    pub(crate) fn set_error(&self, message: String) {
        if let Ok(mut slot) = self.error.lock() {
            *slot = Some(message);
        }
    }
}

/// A destination stops when its session stops or when it is stopped on its own.
#[derive(Clone, Debug)]
pub(crate) struct StopFlags {
    pub session: Arc<AtomicBool>,
    pub own: Arc<AtomicBool>,
}

impl StopFlags {
    fn is_set(&self) -> bool {
        self.session.load(Ordering::Acquire) || self.own.load(Ordering::Acquire)
    }
}

/// Everything an encoder session needs to start sending to one destination.
pub(crate) struct NetSpec {
    pub settings: StreamSettings,
    pub stats: Arc<DestinationStats>,
    pub own_stop: Arc<AtomicBool>,
    pub queue: Arc<SendQueue<ffmpeg::Packet>>,
}

impl NetSpec {
    pub fn new(settings: StreamSettings, stats: Arc<DestinationStats>) -> Self {
        let threshold = Duration::from_millis(settings.drop_threshold_ms.clamp(200, 10_000) as u64);
        Self {
            settings,
            stats,
            own_stop: Arc::new(AtomicBool::new(false)),
            queue: Arc::new(SendQueue::new(threshold)),
        }
    }
}

/// Network state of a destination.
#[derive(Debug, Default)]
pub struct NetworkStats {
    /// Video frames dropped because the network could not keep up.
    pub dropped: AtomicU64,
    /// Current send-queue delay in milliseconds.
    pub queue_ms: AtomicU64,
    state: AtomicU8,
    /// Reconnect attempt in progress (0 when connected).
    pub attempt: AtomicU32,
    pub reconnects: AtomicU32,
}

impl NetworkStats {
    pub fn state(&self) -> StreamState {
        StreamState::from_u8(self.state.load(Ordering::Acquire))
    }

    pub(crate) fn set_state(&self, state: StreamState) {
        self.state.store(state as u8, Ordering::Release);
    }
}

/// One queued packet.
pub struct Entry<T> {
    pub stream: usize,
    pub payload: T,
    pub video: bool,
    pub key: bool,
    /// Presentation time in seconds (encoder clock).
    pub time: f64,
}

struct QueueState<T> {
    entries: VecDeque<Entry<T>>,
    /// Video is accepted again only from the next keyframe.
    wait_key: bool,
    /// Whether video skipped while waiting counts as dropped: yes after congestion, no
    /// right after (re)connecting, where waiting for the forced keyframe is expected.
    count_waiting: bool,
    connected: bool,
    closed: bool,
}

/// Bounded-by-time packet queue between the encoder and the network.
/// Pushing never blocks; when queued video spans more than `threshold` seconds,
/// video is dropped from the front up to the next keyframe (audio is kept).
pub struct SendQueue<T> {
    state: Mutex<QueueState<T>>,
    ready: Condvar,
    threshold: f64,
    pub dropped: AtomicU64,
}

impl<T> SendQueue<T> {
    pub fn new(threshold: Duration) -> Self {
        Self {
            state: Mutex::new(QueueState {
                entries: VecDeque::new(),
                wait_key: true,
                count_waiting: false,
                connected: false,
                closed: false,
            }),
            ready: Condvar::new(),
            threshold: threshold.as_secs_f64(),
            dropped: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, QueueState<T>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn push(&self, entry: Entry<T>) {
        let mut s = self.lock();
        if s.closed || !s.connected {
            return; // nothing to send to; the next connection starts at a fresh keyframe
        }
        if s.wait_key {
            if !(entry.video && entry.key) {
                if entry.video && s.count_waiting {
                    self.dropped.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            s.wait_key = false;
        }
        s.entries.push_back(entry);
        self.trim(&mut s);
        drop(s);
        self.ready.notify_one();
    }

    fn trim(&self, s: &mut QueueState<T>) {
        while span(&s.entries) > self.threshold {
            let first_video = s.entries.iter().position(|e| e.video).unwrap_or(0);
            let next_key = s
                .entries
                .iter()
                .enumerate()
                .skip(first_video + 1)
                .find(|(_, e)| e.video && e.key)
                .map(|(i, _)| i);
            let cut = next_key.unwrap_or(s.entries.len());
            let mut i = 0;
            let mut dropped = 0;
            s.entries.retain(|e| {
                let keep = !e.video || i >= cut;
                i += 1;
                dropped += u64::from(!keep);
                keep
            });
            self.dropped.fetch_add(dropped, Ordering::Relaxed);
            if next_key.is_none() {
                s.wait_key = true;
                s.count_waiting = true;
                break;
            }
        }
    }

    /// Seconds of video currently queued.
    pub fn delay(&self) -> f64 {
        span(&self.lock().entries)
    }

    /// Next entry, waiting up to `timeout`. `None` on timeout or when closed and empty.
    pub fn pop(&self, timeout: Duration) -> Option<Entry<T>> {
        let mut s = self.lock();
        if s.entries.is_empty() && !s.closed {
            s = self
                .ready
                .wait_timeout(s, timeout)
                .map(|(g, _)| g)
                .unwrap_or_else(|e| e.into_inner().0);
        }
        s.entries.pop_front()
    }

    /// Connected: start accepting packets from the next keyframe. Disconnected: discard.
    pub fn set_connected(&self, connected: bool) {
        let mut s = self.lock();
        s.entries.clear();
        s.wait_key = true;
        s.count_waiting = false;
        s.connected = connected;
    }

    pub fn close(&self) {
        self.lock().closed = true;
        self.ready.notify_all();
    }

    pub fn is_closed_and_empty(&self) -> bool {
        let s = self.lock();
        s.closed && s.entries.is_empty()
    }
}

/// A new reference to the same packet data (no copy). Destinations only rewrite timestamps,
/// which live in the packet struct, not in the shared buffer.
pub(crate) fn share(packet: &ffmpeg::Packet) -> ffmpeg::Packet {
    use ffmpeg::packet::{Mut, Ref};
    let mut shared = ffmpeg::Packet::empty();
    // SAFETY: both pointers are valid packets; `av_packet_ref` adds a buffer reference
    // (or copies if the source isn't reference counted).
    let r = unsafe { ffmpeg::ffi::av_packet_ref(shared.as_mut_ptr(), packet.as_ptr()) };
    if r < 0 {
        return packet.clone();
    }
    shared
}

fn span<T>(entries: &VecDeque<Entry<T>>) -> f64 {
    let first = entries.iter().find(|e| e.video).map(|e| e.time);
    let last = entries.iter().rev().find(|e| e.video).map(|e| e.time);
    match (first, last) {
        (Some(a), Some(b)) => b - a,
        _ => 0.0,
    }
}

/// Polled by FFmpeg during blocking network calls: abort once Stop has been requested
/// for longer than [`STOP_GRACE`].
struct Abort {
    stop: StopFlags,
    since: Mutex<Option<Instant>>,
}

impl Abort {
    fn aborted(&self) -> bool {
        if !self.stop.is_set() {
            return false;
        }
        let Ok(mut since) = self.since.lock() else {
            return true;
        };
        since.get_or_insert_with(Instant::now).elapsed() >= STOP_GRACE
    }
}

extern "C" fn interrupt(opaque: *mut c_void) -> c_int {
    // SAFETY: `opaque` points to the `Abort` owned by the `Connection` that also owns the
    // context; the context is freed before the `Abort` (field order).
    let abort = unsafe { &*(opaque as *const Abort) };
    c_int::from(abort.aborted())
}

/// An open network output.
struct Connection {
    // Drop order matters: the context goes before the `Abort` its callback points to.
    output: ffmpeg::format::context::Output,
    _abort: Arc<Abort>,
    specs: Vec<StreamSpec>,
    /// Time of the first packet sent on this connection (rebased to 0).
    t0: Option<f64>,
}

/// Why [`Connection::open`] failed: reaching the server, or setting up the output locally.
#[derive(Debug)]
enum OpenError {
    Network(MediaError),
    Setup(MediaError),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Network(e) | OpenError::Setup(e) => e.fmt(f),
        }
    }
}

impl Connection {
    fn open(
        url: &str,
        protocol: Protocol,
        bearer: &str,
        kbps: u32,
        specs: &[StreamSpec],
        abort: Arc<Abort>,
    ) -> Result<Self, OpenError> {
        let setup = OpenError::Setup;
        let network = |e: ffmpeg::Error| OpenError::Network(e.into());
        crate::init();
        let c_url = CString::new(url).map_err(|_| setup(MediaError::Io("invalid URL".into())))?;
        let c_format = CString::new(protocol.format_name())
            .map_err(|_| setup(MediaError::Io("format".into())))?;
        // SAFETY: plain FFmpeg C API use; the context is wrapped (and so freed) right after
        // allocation, and the interrupt opaque outlives it (see `Connection` field order).
        let mut output = unsafe {
            let mut ctx = std::ptr::null_mut();
            let r = ffmpeg::ffi::avformat_alloc_output_context2(
                &mut ctx,
                std::ptr::null(),
                c_format.as_ptr(),
                c_url.as_ptr(),
            );
            if r < 0 || ctx.is_null() {
                return Err(setup(ffmpeg::Error::from(r).into()));
            }
            (*ctx).interrupt_callback = ffmpeg::ffi::AVIOInterruptCB {
                callback: Some(interrupt),
                opaque: Arc::as_ptr(&abort) as *mut c_void,
            };
            let output = ffmpeg::format::context::Output::wrap(ctx);
            let nofile = ((*(*ctx).oformat).flags & ffmpeg::ffi::AVFMT_NOFILE as c_int) != 0;
            if !nofile {
                let mut opts = Dictionary::new();
                opts.set("rw_timeout", RW_TIMEOUT_US);
                if protocol == Protocol::Rtmp {
                    opts.set("send_buffer_size", &send_buffer_bytes(kbps).to_string());
                }
                let mut raw = opts.disown();
                let r = ffmpeg::ffi::avio_open2(
                    &mut (*ctx).pb,
                    c_url.as_ptr(),
                    ffmpeg::ffi::AVIO_FLAG_WRITE as c_int,
                    &(*ctx).interrupt_callback,
                    &mut raw,
                );
                drop(Dictionary::own(raw));
                if r < 0 {
                    return Err(network(ffmpeg::Error::from(r)));
                }
            }
            output
        };
        for spec in specs {
            let mut stream = output
                .add_stream(ffmpeg::encoder::find(spec.parameters.id()))
                .map_err(|e| setup(e.into()))?;
            stream.set_parameters(spec.parameters.clone());
            stream.set_time_base(spec.time_base);
            // SAFETY: resetting the codec tag lets the muxer pick its own (as in `Muxer`). The
            // frame rate goes into the stream's metadata, which services read to prepare the
            // video for viewers; the muxer only takes it from the stream.
            unsafe {
                let raw = stream.as_mut_ptr();
                (*(*raw).codecpar).codec_tag = 0;
                if spec.is_video {
                    (*raw).avg_frame_rate = (*(*raw).codecpar).framerate;
                }
            }
        }
        let mut options = Dictionary::new();
        match protocol {
            Protocol::Rtmp => options.set("flvflags", "no_duration_filesize"),
            Protocol::Whip if !bearer.is_empty() => options.set("authorization", bearer),
            _ => {}
        }
        // WHIP, SRT and RIST do their handshake here.
        output.write_header_with(options).map_err(network)?;
        Ok(Self {
            output,
            _abort: abort,
            specs: specs.to_vec(),
            t0: None,
        })
    }

    /// Writes one packet with timestamps rebased to this connection. Returns bytes written.
    fn write(&mut self, entry: Entry<ffmpeg::Packet>) -> Result<u64, MediaError> {
        let t0 = *self.t0.get_or_insert(entry.time);
        if entry.time < t0 {
            return Ok(0); // audio from just before the first keyframe
        }
        let Some(spec) = self.specs.get(entry.stream) else {
            return Ok(0);
        };
        let tb = spec.time_base;
        let offset = (t0 * tb.1 as f64 / tb.0.max(1) as f64).round() as i64;
        let mut packet = entry.payload;
        packet.set_pts(packet.pts().map(|v| v - offset));
        packet.set_dts(packet.dts().map(|v| v - offset));
        let target = self
            .output
            .stream(entry.stream)
            .map(|s| s.time_base())
            .unwrap_or(tb);
        packet.rescale_ts(tb, target);
        packet.set_stream(entry.stream);
        packet.set_position(-1);
        let size = packet.size() as u64;
        packet.write_interleaved(&mut self.output)?;
        Ok(size)
    }

    fn finish(mut self) {
        if let Err(e) = self.output.write_trailer() {
            tracing::debug!(error = %e, "stream trailer");
        }
    }
}

/// The network target of an encoder session.
pub(crate) struct NetTarget {
    pub queue: Arc<SendQueue<ffmpeg::Packet>>,
    pub force_key: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl NetTarget {
    pub fn start(
        spec: NetSpec,
        specs: Vec<StreamSpec>,
        session_stop: Arc<AtomicBool>,
    ) -> Result<Self, MediaError> {
        let NetSpec {
            settings,
            stats,
            own_stop,
            queue,
        } = spec;
        let stop = StopFlags {
            session: session_stop,
            own: own_stop,
        };
        let force_key = Arc::new(AtomicBool::new(false));
        let thread = {
            let (queue, force_key) = (queue.clone(), force_key.clone());
            std::thread::Builder::new()
                .name("estream-stream-send".into())
                .spawn(move || send_loop(settings, specs, queue, force_key, stop, stats))
                .map_err(|e| MediaError::Io(e.to_string()))?
        };
        Ok(Self {
            queue,
            force_key,
            thread: Some(thread),
        })
    }

    /// Lets the sender flush what is queued (bounded by the stop grace) and joins it.
    pub fn finish(mut self) {
        self.queue.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Tries before a destination that hasn't been live gives up.
pub const FIRST_TRIES: u32 = 3;
/// A connection counts as live once it has run this long without an error.
const STABLE_AFTER: Duration = Duration::from_secs(10);

/// What the sender does after a try ends badly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Retry,
    GiveUp,
}

/// The retry policy: a few quick tries before the destination has been live, the configured
/// back-off after. The attempt count resets only when a connection proves stable, so a server
/// that accepts and then drops every connection still runs out of attempts.
#[derive(Debug)]
struct Retries {
    reconnect: bool,
    max: u32,
    /// A connection has run for [`STABLE_AFTER`].
    was_live: bool,
    /// Failed tries since the last stable connection.
    attempt: u32,
}

impl Retries {
    fn new(settings: &StreamSettings) -> Self {
        Self {
            reconnect: settings.reconnect,
            max: settings.max_retries,
            was_live: false,
            attempt: 0,
        }
    }

    /// The state to show while connecting or waiting to retry.
    fn state(&self) -> StreamState {
        if self.was_live && self.attempt > 0 {
            StreamState::Reconnecting
        } else {
            StreamState::Connecting
        }
    }

    fn stable(&mut self) {
        self.was_live = true;
        self.attempt = 0;
    }

    /// A try failed; `refused` when the server closed the stream while connecting, which the
    /// same key will get again.
    fn failed(&mut self, refused: bool) -> Next {
        let give_up = !self.reconnect
            || if self.was_live {
                self.attempt >= self.max
            } else {
                refused || self.attempt + 1 >= FIRST_TRIES
            };
        if give_up {
            return Next::GiveUp;
        }
        self.attempt += 1;
        Next::Retry
    }
}

fn send_loop(
    settings: StreamSettings,
    specs: Vec<StreamSpec>,
    queue: Arc<SendQueue<ffmpeg::Packet>>,
    force_key: Arc<AtomicBool>,
    stop: StopFlags,
    stats: Arc<DestinationStats>,
) {
    let url = settings.url();
    let shown = redact(&url);
    let protocol = settings.protocol().unwrap_or(Protocol::Rtmp);
    let bearer = if protocol == Protocol::Whip {
        settings.key.trim().to_owned()
    } else {
        String::new()
    };
    let net = &stats.network;
    let mut retries = Retries::new(&settings);
    let fail = |message: String| {
        tracing::error!(url = %shown, %message, "stream failed");
        stats.set_error(message);
    };
    // Why a connect failed, in words; slow (a lookup and a probe), so only when it decides
    // something.
    let explain = || failure::classify_unless(&url, protocol, || stop.is_set());
    loop {
        if stop.is_set() {
            break;
        }
        net.set_state(retries.state());
        let abort = Arc::new(Abort {
            stop: stop.clone(),
            since: Mutex::new(None),
        });
        // The plain reason for this try's failure, and whether the server refused the stream.
        let (reason, refused) = match Connection::open(
            &url,
            protocol,
            &bearer,
            settings.bitrate_kbps,
            &specs,
            abort,
        ) {
            Ok(mut conn) => {
                tracing::info!(url = %shown, protocol = protocol.label(), "stream connected");
                if retries.attempt > 0 {
                    net.reconnects.fetch_add(1, Ordering::Relaxed);
                }
                let connected = Instant::now();
                let mut stable = false;
                queue.set_connected(true);
                force_key.store(true, Ordering::Release);
                net.set_state(StreamState::Live);
                let error = loop {
                    if stop.is_set() && queue.is_closed_and_empty() {
                        break None;
                    }
                    if !stable && connected.elapsed() >= STABLE_AFTER {
                        stable = true;
                        retries.stable();
                        net.attempt.store(0, Ordering::Relaxed);
                    }
                    net.queue_ms
                        .store((queue.delay() * 1000.0) as u64, Ordering::Relaxed);
                    net.dropped
                        .store(queue.dropped.load(Ordering::Relaxed), Ordering::Relaxed);
                    let Some(entry) = queue.pop(Duration::from_millis(100)) else {
                        continue;
                    };
                    match conn.write(entry) {
                        Ok(n) => {
                            stats.bytes.fetch_add(n, Ordering::Relaxed);
                        }
                        Err(e) => break Some(e),
                    }
                };
                queue.set_connected(false);
                let Some(e) = error else {
                    conn.finish();
                    break;
                };
                drop(conn);
                if stop.is_set() {
                    break;
                }
                tracing::warn!(url = %shown, error = %e, stable, "stream disconnected");
                let reason = if stable {
                    format!("Lost the connection to {shown}: {e}")
                } else {
                    Failure::ClosedEarly.message().to_owned()
                };
                (reason, false)
            }
            Err(e) => {
                if stop.is_set() {
                    break;
                }
                tracing::warn!(url = %shown, error = %e, attempt = retries.attempt, "stream connect failed");
                match e {
                    OpenError::Setup(e) => {
                        (format!("Couldn't start the stream to {shown}: {e}"), false)
                    }
                    OpenError::Network(e) => {
                        let decisive = !retries.was_live
                            || !retries.reconnect
                            || retries.attempt >= retries.max;
                        let failure = if decisive { explain() } else { None };
                        if stop.is_set() {
                            break;
                        }
                        let reason = match failure {
                            Some(f) => f.message().to_owned(),
                            None => format!("Couldn't connect to {shown}: {e}"),
                        };
                        (reason, failure == Some(Failure::Refused))
                    }
                }
            }
        };
        if retries.failed(refused) == Next::GiveUp {
            fail(if retries.was_live && retries.attempt > 0 {
                format!(
                    "Gave up reconnecting after {} attempts. {reason}",
                    retries.attempt
                )
            } else {
                reason
            });
            break;
        }
        net.attempt.store(retries.attempt, Ordering::Relaxed);
        net.set_state(retries.state());
        let until = Instant::now() + settings.retry_delay(retries.attempt);
        while Instant::now() < until && !stop.is_set() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    // The encoder may keep running for other destinations; stop accepting packets.
    queue.close();
    net.dropped
        .store(queue.dropped.load(Ordering::Relaxed), Ordering::Relaxed);
    net.set_state(StreamState::Stopped);
    tracing::info!(url = %shown, "stream stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retries(max: u32) -> Retries {
        Retries::new(&StreamSettings {
            max_retries: max,
            ..StreamSettings::default()
        })
    }

    #[test]
    fn the_stream_says_its_frame_rate() {
        // The same header goes to a server; a file is easier to read back.
        let path = std::env::temp_dir().join(format!("clutch-header-{}.flv", std::process::id()));
        let mut parameters = ffmpeg::codec::Parameters::new();
        // SAFETY: plain fields of parameters owned here.
        unsafe {
            let p = parameters.as_mut_ptr();
            (*p).codec_type = ffmpeg::ffi::AVMediaType::AVMEDIA_TYPE_VIDEO;
            (*p).codec_id = ffmpeg::ffi::AVCodecID::AV_CODEC_ID_H264;
            ((*p).width, (*p).height) = (1280, 720);
            (*p).framerate = ffmpeg::ffi::AVRational { num: 60, den: 1 };
        }
        let spec = StreamSpec::new(parameters, ffmpeg::Rational(1, 60), true);
        let abort = Arc::new(Abort {
            stop: StopFlags {
                session: Arc::default(),
                own: Arc::default(),
            },
            since: Mutex::new(None),
        });
        let url = path.to_string_lossy();
        Connection::open(&url, Protocol::Rtmp, "", 6_000, &[spec], abort)
            .unwrap_or_else(|e| panic!("{e}"))
            .finish();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        // "framerate" as a number (0), 60.0.
        let mut wanted = b"framerate\0".to_vec();
        wanted.extend(60f64.to_be_bytes());
        assert!(bytes.windows(wanted.len()).any(|w| w == wanted));
    }

    #[test]
    fn the_send_buffer_reaches_far_servers() {
        // Enough on its way for a 500 ms round trip at any bitrate, and about a second at most
        // above the smallest size.
        for kbps in [1_000, 2_000, 6_000, 10_000, 50_000] {
            let bytes = f64::from(send_buffer_bytes(kbps));
            let seconds = bytes * 8.0 / (f64::from(kbps) * 1000.0);
            assert!(seconds >= 0.5, "{kbps}: {seconds}");
            assert!(seconds <= 1.01 || bytes == 262_144.0, "{kbps}: {seconds}");
        }
    }

    #[test]
    fn first_connection_gives_up_after_three_tries() {
        let mut r = retries(25);
        assert_eq!(r.state(), StreamState::Connecting);
        assert_eq!(r.failed(false), Next::Retry);
        assert_eq!(r.failed(false), Next::Retry);
        assert_eq!(
            r.state(),
            StreamState::Connecting,
            "never Reconnecting before live"
        );
        assert_eq!(r.attempt + 1, FIRST_TRIES);
        assert_eq!(r.failed(false), Next::GiveUp);
    }

    #[test]
    fn refused_first_connection_gives_up_at_once() {
        assert_eq!(retries(25).failed(true), Next::GiveUp);
    }

    #[test]
    fn live_stream_reconnects_up_to_the_limit() {
        let mut r = retries(2);
        r.stable();
        // A refusal after being live is retried: the platform may come back.
        assert_eq!(r.failed(true), Next::Retry);
        assert_eq!(r.state(), StreamState::Reconnecting);
        assert_eq!(r.failed(false), Next::Retry);
        assert_eq!(r.failed(false), Next::GiveUp);
    }

    #[test]
    fn early_drops_count_until_a_connection_is_stable() {
        let mut r = retries(3);
        r.stable();
        // Connect, drop within 10 s, again and again: the count keeps rising.
        for _ in 0..3 {
            assert_eq!(r.failed(false), Next::Retry);
        }
        assert_eq!(r.failed(false), Next::GiveUp);
        // A stable connection starts the count over.
        let mut r = retries(3);
        r.stable();
        r.failed(false);
        r.failed(false);
        r.stable();
        assert_eq!(r.attempt, 0);
    }

    #[test]
    fn reconnect_off_gives_up_on_the_first_failure() {
        let mut r = Retries::new(&StreamSettings {
            reconnect: false,
            ..StreamSettings::default()
        });
        assert_eq!(r.failed(false), Next::GiveUp);
        r.stable();
        assert_eq!(r.failed(false), Next::GiveUp);
    }

    fn queue() -> SendQueue<u32> {
        let q = SendQueue::new(Duration::from_millis(500));
        q.set_connected(true);
        q
    }

    fn video(q: &SendQueue<u32>, n: u32, key: bool) {
        q.push(Entry {
            stream: 0,
            payload: n,
            video: true,
            key,
            time: n as f64 * 0.1,
        });
    }

    fn audio(q: &SendQueue<u32>, n: u32) {
        q.push(Entry {
            stream: 1,
            payload: 1000 + n,
            video: false,
            key: true,
            time: n as f64 * 0.1,
        });
    }

    fn drain(q: &SendQueue<u32>) -> Vec<u32> {
        std::iter::from_fn(|| q.pop(Duration::ZERO).map(|e| e.payload)).collect()
    }

    #[test]
    fn waits_for_a_keyframe_first() {
        let q = queue();
        video(&q, 0, false);
        audio(&q, 0);
        video(&q, 1, true);
        audio(&q, 1);
        assert_eq!(drain(&q), [1, 1001]);
        // Waiting for the first keyframe after connecting is not a network drop.
        assert_eq!(q.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn congestion_drops_video_to_the_next_keyframe_and_keeps_audio() {
        let q = queue();
        // Keyframes every 3 frames (0.3 s); threshold 0.5 s.
        for n in 0..8 {
            video(&q, n, n % 3 == 0);
            audio(&q, n);
        }
        let out = drain(&q);
        let videos: Vec<u32> = out.iter().copied().filter(|v| *v < 1000).collect();
        let audios = out.iter().filter(|v| **v >= 1000).count();
        assert_eq!(videos.first(), Some(&3), "starts at a keyframe: {out:?}");
        assert_eq!(videos, [3, 4, 5, 6, 7]);
        assert_eq!(audios, 8, "audio is never dropped");
        assert_eq!(q.dropped.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn congestion_without_a_later_keyframe_waits_for_one() {
        let q = queue();
        video(&q, 0, true);
        for n in 1..8 {
            video(&q, n, false);
        }
        assert!(drain(&q).is_empty());
        video(&q, 8, false);
        video(&q, 9, true);
        assert_eq!(drain(&q), [9]);
        // v0..v6 dropped by congestion, then v7 and v8 while waiting for a keyframe.
        assert_eq!(q.dropped.load(Ordering::Relaxed), 9);
    }

    #[test]
    fn disconnected_queue_discards() {
        let q = queue();
        q.set_connected(false);
        video(&q, 0, true);
        assert!(drain(&q).is_empty());
        assert_eq!(q.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn closed_queue_returns_promptly() {
        let q = queue();
        q.close();
        let t = Instant::now();
        assert!(q.pop(Duration::from_secs(5)).is_none());
        assert!(t.elapsed() < Duration::from_secs(1));
    }
}
