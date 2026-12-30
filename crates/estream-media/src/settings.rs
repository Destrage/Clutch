//! Recording settings (stored in app settings, per user, not in the scene collection).

use estream_core::CanvasId;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    /// Matroska: survives crashes (default).
    #[default]
    Mkv,
    /// Fragmented MP4: crash-safe and widely playable.
    FragmentedMp4,
    Mp4,
    Mov,
}

impl Container {
    pub const ALL: [Container; 4] = [
        Container::Mkv,
        Container::FragmentedMp4,
        Container::Mp4,
        Container::Mov,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Container::Mkv => "mkv",
            Container::FragmentedMp4 | Container::Mp4 => "mp4",
            Container::Mov => "mov",
        }
    }

    pub fn format_name(self) -> &'static str {
        match self {
            Container::Mkv => "matroska",
            Container::FragmentedMp4 | Container::Mp4 => "mp4",
            Container::Mov => "mov",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Container::Mkv => "MKV (crash-safe)",
            Container::FragmentedMp4 => "Fragmented MP4 (crash-safe)",
            Container::Mp4 => "MP4",
            Container::Mov => "MOV",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    #[default]
    H264,
    Hevc,
    Av1,
}

impl VideoCodec {
    pub const ALL: [VideoCodec; 3] = [VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1];

    pub fn label(self) -> &'static str {
        match self {
            VideoCodec::H264 => "H.264",
            VideoCodec::Hevc => "HEVC (H.265)",
            VideoCodec::Av1 => "AV1",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateControl {
    Cbr,
    Vbr,
    /// Constant quality (CQP/CQ/CRF depending on the encoder).
    #[default]
    ConstantQuality,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Performance,
    #[default]
    Balanced,
    Quality,
}

/// The size an output encodes at. Smaller sizes are scaled on the GPU; the canvas, its
/// scenes and the preview keep their size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputSize {
    #[default]
    Canvas,
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "480p")]
    P480,
}

impl OutputSize {
    pub const ALL: [OutputSize; 3] = [OutputSize::Canvas, OutputSize::P720, OutputSize::P480];

    pub fn label(self) -> &'static str {
        match self {
            OutputSize::Canvas => "Same as canvas",
            OutputSize::P720 => "720p",
            OutputSize::P480 => "480p",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    /// The shorter side in pixels (`None` = the canvas size).
    pub fn short_side(self) -> Option<u32> {
        match self {
            OutputSize::Canvas => None,
            OutputSize::P720 => Some(720),
            OutputSize::P480 => Some(480),
        }
    }

    /// The engine frame format for this size on a `canvas_fps` canvas, at half its rate
    /// when `half_fps` (see [`halves`]).
    pub fn format(self, half_fps: bool, canvas_fps: f64) -> estream_engine::FrameFormat {
        estream_engine::FrameFormat {
            short_side: self.short_side(),
            step: if halves(half_fps, canvas_fps) { 2 } else { 1 },
        }
    }
}

/// The size of recordings of single sources (never enlarged).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceSize {
    #[default]
    Own,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "720p")]
    P720,
}

impl SourceSize {
    pub const ALL: [SourceSize; 3] = [SourceSize::Own, SourceSize::P1080, SourceSize::P720];

    pub fn label(self) -> &'static str {
        match self {
            SourceSize::Own => "Same as the source",
            SourceSize::P1080 => "1080p",
            SourceSize::P720 => "720p",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    /// The file's size for a `width` × `height` source: its shape kept, both sides even, and no
    /// side past `most` (what the codec's hardware encoders take).
    pub fn of(self, width: u32, height: u32, most: u32) -> (u32, u32) {
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let short = match self {
            SourceSize::Own => f64::INFINITY,
            SourceSize::P1080 => 1080.0,
            SourceSize::P720 => 720.0,
        };
        let k = (short / w.min(h)).min(f64::from(most) / w.max(h)).min(1.0);
        let even = |v: f64| (((v * k) / 2.0 + 1e-6).floor() as u32 * 2).max(2);
        (even(w), even(h))
    }
}

/// Whether "half the frame rate" halves a `canvas_fps` canvas: only from 48 fps up (60 → 30,
/// 50 → 25), so a 30 fps canvas never drops to 15.
pub fn halves(half_fps: bool, canvas_fps: f64) -> bool {
    half_fps && canvas_fps >= 47.5
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCodec {
    #[default]
    Aac,
    Opus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingSettings {
    pub folder: PathBuf,
    /// File name pattern (without extension): `strftime` date codes, plus `{setup}` and
    /// `{canvas}` for the setup's and the recorded canvas's names.
    pub filename: String,
    /// The open setup's name, for `{setup}` in the file name. Set by the app.
    #[serde(skip)]
    pub setup: String,
    pub container: Container,
    pub codec: VideoCodec,
    /// `"auto"` or an FFmpeg encoder name such as `h264_nvenc`.
    pub encoder: String,
    pub rate_control: RateControl,
    pub bitrate_kbps: u32,
    /// Quality level for constant-quality mode (lower = better; ~18–28).
    pub quality: u32,
    pub keyframe_seconds: u32,
    pub preset: Preset,
    pub audio_codec: AudioCodec,
    pub audio_bitrate_kbps: u32,
    /// Bitmask of audio tracks to record (bit 0 = track 1).
    pub tracks: u8,
    /// Also write each audio source on its own track (recordings and the replay buffer).
    pub source_tracks: bool,
    pub replay_seconds: u32,
    /// Remux MKV recordings to MP4 after they stop.
    pub auto_remux: bool,
    /// Canvas to record (`None` = the first canvas). Also used for the replay buffer.
    pub canvas: Option<CanvasId>,
    /// Record every canvas at once (one file each).
    pub all_canvases: bool,
    /// Record only the sources taken along, each to its own file, and no canvas.
    pub sources_only: bool,
    /// Recording size and frame rate (half = every other canvas frame).
    pub size: OutputSize,
    pub half_fps: bool,
    /// The replay buffer's size and frame rate.
    pub replay_size: OutputSize,
    pub replay_half_fps: bool,
    /// Recordings of single sources: their size, half the frame rate, and what is behind
    /// see-through parts.
    pub source_size: SourceSize,
    pub source_half_fps: bool,
    pub source_background: estream_core::Rgba8,
    /// A source's file also carries the full mix, after its own sound. Without own sound it always
    /// gets the mix.
    pub source_full_mix: bool,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        let folder = dirs_video().join("Clutch");
        Self {
            folder,
            filename: DEFAULT_FILENAME.into(),
            setup: String::new(),
            container: Container::Mkv,
            codec: VideoCodec::H264,
            encoder: "auto".into(),
            rate_control: RateControl::ConstantQuality,
            bitrate_kbps: 12_000,
            quality: 22,
            keyframe_seconds: 2,
            preset: Preset::Balanced,
            audio_codec: AudioCodec::Aac,
            audio_bitrate_kbps: 192,
            tracks: 0b1,
            source_tracks: true,
            replay_seconds: 30,
            auto_remux: false,
            canvas: None,
            all_canvases: false,
            sources_only: false,
            size: OutputSize::Canvas,
            half_fps: false,
            replay_size: OutputSize::Canvas,
            replay_half_fps: false,
            source_size: SourceSize::Own,
            source_half_fps: false,
            source_background: estream_core::Rgba8::new(0, 0, 0, 255),
            source_full_mix: true,
        }
    }
}

/// The file name pattern new settings start with.
pub const DEFAULT_FILENAME: &str = "{setup} - {canvas} - Clutch %Y-%m-%d %H-%M-%S";
/// The pattern before setup and canvas names were part of it.
pub const OLD_DEFAULT_FILENAME: &str = "Clutch %Y-%m-%d %H-%M-%S";

/// A file name from `pattern`: date codes filled from `now`, then `{setup}` and `{canvas}`
/// (after the date codes, so a `%` in a name stays as typed). Characters files can't hold
/// become `-`, and separators left around an empty name are dropped.
pub fn file_stem(
    pattern: &str,
    setup: &str,
    canvas: &str,
    now: chrono::DateTime<chrono::Local>,
) -> String {
    use std::fmt::Write;
    let mut dated = String::new();
    // An invalid date code would make `format` fail; keep the pattern as typed then.
    if write!(dated, "{}", now.format(pattern)).is_err() {
        dated = pattern.to_owned();
    }
    let stem = dated
        .replace("{setup}", &safe_name(setup))
        .replace("{canvas}", &safe_name(canvas));
    // "{setup} - {canvas} - …" with no setup name: no stray " - " left over.
    let mut stem = stem.trim().to_owned();
    while stem.contains(" -  - ") {
        stem = stem.replace(" -  - ", " - ");
    }
    let stem = stem
        .trim_start_matches(|c: char| c == '-' || c.is_whitespace())
        .trim_end_matches(|c: char| c == '-' || c == '.' || c.is_whitespace());
    if stem.is_empty() {
        "Clutch".into()
    } else {
        stem.to_owned()
    }
}

/// `name` with the characters Windows, macOS and Linux file names can't hold replaced.
pub(crate) fn safe_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

fn dirs_video() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join("Videos"))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl RecordingSettings {
    /// A single source's file for a `width` × `height` picture next to a canvas at `fps`: its
    /// size, and whether it gets half the frames (`slow`: the source has no more than that).
    pub fn source_file(&self, width: u32, height: u32, fps: f64, slow: bool) -> (u32, u32, bool) {
        // Hardware H.264 encoders end at 4096 pixels, the others at 8192.
        let most = match self.codec {
            VideoCodec::H264 => 4096,
            _ => 8192,
        };
        let (width, height) = self.source_size.of(width, height, most);
        let half = slow || halves(self.source_half_fps, fps);
        (width, height, half)
    }

    /// These settings with the replay buffer's size and frame rate in place of the
    /// recording's.
    pub fn for_replay(&self) -> Self {
        Self {
            size: self.replay_size,
            half_fps: self.replay_half_fps,
            ..self.clone()
        }
    }

    /// A new, unused file path for a recording of `canvas` started now.
    pub fn next_path(&self, canvas: &str, suffix: &str, container: Container) -> PathBuf {
        let stem = file_stem(&self.filename, &self.setup, canvas, chrono::Local::now());
        let stem = format!("{stem}{suffix}");
        let mut path = self
            .folder
            .join(format!("{stem}.{}", container.extension()));
        let mut n = 2;
        while path.exists() {
            path = self
                .folder
                .join(format!("{stem} ({n}).{}", container.extension()));
            n += 1;
        }
        path
    }
}

/// Streaming service presets. They only prefill the server; it stays editable because
/// ingest hosts change over time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Twitch,
    YouTube,
    Facebook,
    Kick,
    Rumble,
    TikTok,
    #[default]
    Custom,
}

impl Service {
    pub const ALL: [Service; 7] = [
        Service::Twitch,
        Service::YouTube,
        Service::Facebook,
        Service::Kick,
        Service::Rumble,
        Service::TikTok,
        Service::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Service::Twitch => "Twitch",
            Service::YouTube => "YouTube",
            Service::Facebook => "Facebook Live",
            Service::Kick => "Kick",
            Service::Rumble => "Rumble",
            Service::TikTok => "TikTok",
            Service::Custom => "Custom (RTMP, SRT, RIST, WHIP)",
        }
    }

    /// Server prefilled when the service is picked (empty for custom, and for TikTok, whose key
    /// page gives a server with each key).
    pub fn default_server(self) -> &'static str {
        match self {
            Service::Twitch => "rtmp://live.twitch.tv/app",
            Service::YouTube => "rtmps://a.rtmps.youtube.com/live2",
            Service::Facebook => "rtmps://live-api-s.facebook.com:443/rtmp/",
            // Kick's ingest (Amazon IVS), the same for every channel.
            Service::Kick => "rtmps://fa723fc1b171.global-contribute.live-video.net/app/",
            // The static key's page shows the server too, in case Rumble gives another one.
            Service::Rumble => "rtmp://rtmp.rumble.com/live",
            Service::TikTok | Service::Custom => "",
        }
    }

    /// Whether the platform's page gives a new server and key for a stream, so the saved ones may
    /// be too old to use again.
    pub fn key_changes(self) -> bool {
        self == Service::TikTok
    }

    /// Whether the platform shows streams upright, with bars around a landscape picture.
    pub fn is_portrait(self) -> bool {
        self == Service::TikTok
    }

    /// Highest video bitrate the service accepts for H.264, if it publishes one.
    pub fn max_video_kbps(self) -> Option<u32> {
        match self {
            Service::Twitch => Some(6_000),
            Service::Kick | Service::Rumble => Some(8_000),
            _ => None,
        }
    }

    /// The platforms offered in the quick Go Live box (Custom stays in Settings).
    pub const PLATFORMS: [Service; 6] = [
        Service::Twitch,
        Service::YouTube,
        Service::Kick,
        Service::Facebook,
        Service::Rumble,
        Service::TikTok,
    ];

    /// The platform's recommended H.264 video bitrate for a canvas (its published guidance,
    /// capped at its limit). Vertical canvases use their short side like landscape ones.
    pub fn recommended_kbps(self, width: u32, height: u32, fps: f64) -> u32 {
        let lines = width.min(height);
        let high_fps = fps > 40.0;
        let kbps = match self {
            Service::Twitch => match (lines >= 1080, high_fps) {
                (true, true) => 6_000,
                (true, false) | (false, true) => 4_500,
                (false, false) => 3_000,
            },
            Service::YouTube => match (lines, high_fps) {
                (l, true) if l >= 1440 => 18_000,
                (l, false) if l >= 1440 => 12_000,
                (l, true) if l >= 1080 => 9_000,
                (l, false) if l >= 1080 => 6_000,
                (_, true) => 6_000,
                (_, false) => 4_000,
            },
            Service::Kick => match (lines >= 1080, high_fps) {
                (true, true) => 8_000,
                (true, false) => 6_000,
                (false, _) => 4_500,
            },
            // The top of Rumble's published ranges.
            Service::Rumble => match (lines >= 1080, high_fps) {
                (true, true) => 6_000,
                (true, false) => 4_500,
                (false, true) => 4_000,
                (false, false) => 3_000,
            },
            Service::Facebook => {
                if lines >= 1080 {
                    6_000
                } else {
                    4_000
                }
            }
            // TikTok publishes nothing that could be read; streaming guides say about 2,500.
            Service::TikTok => 2_500,
            Service::Custom => {
                if lines >= 1080 {
                    6_000
                } else {
                    4_500
                }
            }
        };
        self.max_video_kbps().map_or(kbps, |max| kbps.min(max))
    }

    /// The most H.264 video bitrate worth sending to the platform for a canvas, used when the
    /// upload allows it: Twitch's and Kick's limits, the top of YouTube's published range.
    /// `None` for a custom server (its own bitrate is the ceiling).
    pub fn ceiling_kbps(self, width: u32, height: u32, fps: f64) -> Option<u32> {
        let lines = width.min(height);
        let high_fps = fps > 40.0;
        Some(match self {
            Service::Twitch => 6_000,
            Service::Kick | Service::Rumble => 8_000,
            Service::YouTube => match (lines, high_fps) {
                (l, true) if l >= 2160 => 50_000,
                (l, false) if l >= 2160 => 42_000,
                (l, true) if l >= 1440 => 34_000,
                (l, false) if l >= 1440 => 21_000,
                (l, true) if l >= 1080 => 17_000,
                (l, false) if l >= 1080 => 14_000,
                (l, _) if l >= 720 => 8_000,
                _ => 4_000,
            },
            // The top of Facebook's published ranges.
            Service::Facebook => match (lines >= 1080, high_fps) {
                (true, true) => 9_000,
                (true, false) | (false, true) => 6_000,
                (false, false) => 4_000,
            },
            Service::TikTok => 2_500,
            Service::Custom => return None,
        })
    }

    /// Below this H.264 bitrate the canvas looks noticeably soft on the platform (YouTube's
    /// published minimums; the usual guidance elsewhere).
    pub fn minimum_kbps(self, width: u32, height: u32, fps: f64) -> u32 {
        let lines = width.min(height);
        let high_fps = fps > 40.0;
        if self == Service::YouTube {
            return match (lines, high_fps) {
                (l, true) if l >= 2160 => 14_000,
                (l, false) if l >= 2160 => 11_000,
                (l, true) if l >= 1440 => 8_000,
                (l, false) if l >= 1440 => 7_000,
                (l, true) if l >= 1080 => 6_000,
                (l, false) if l >= 1080 => 5_000,
                (l, _) if l >= 720 => 3_000,
                _ => 1_000,
            };
        }
        if self == Service::TikTok {
            return 1_500;
        }
        match (lines, high_fps) {
            (l, true) if l >= 1080 => 4_500,
            (l, false) if l >= 1080 => 3_500,
            (l, true) if l >= 720 => 3_000,
            (l, false) if l >= 720 => 2_500,
            _ => 1_500,
        }
    }

    /// The page where the platform shows your stream key.
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            Service::Twitch => Some("https://dashboard.twitch.tv/settings/stream"),
            Service::YouTube => Some("https://www.youtube.com/live_dashboard"),
            Service::Kick => Some("https://kick.com/dashboard/settings/stream"),
            Service::Rumble => Some("https://rumble.com/account/static-stream-key"),
            Service::Facebook => Some("https://www.facebook.com/live/producer"),
            Service::TikTok => Some("https://livecenter.tiktok.com/producer"),
            Service::Custom => None,
        }
    }

    /// Recognises a platform that people add as a custom server from the server's address.
    pub fn from_server(server: &str) -> Option<Service> {
        let rest = server.split_once("://").map_or(server, |(_, r)| r);
        let host = rest.split(['/', ':']).next().unwrap_or_default();
        let host = host.trim().to_ascii_lowercase();
        let on = |domain: &str| {
            host.strip_suffix(domain)
                .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
        };
        if on("rumble.com") {
            Some(Service::Rumble)
        } else if on("tiktok.com") {
            Some(Service::TikTok)
        } else if on("facebook.com") {
            Some(Service::Facebook)
        } else {
            None
        }
    }

    /// Recognises the platform from a stream key's format.
    pub fn from_key(key: &str) -> Option<Service> {
        let key = key.trim();
        if key.starts_with("live_") {
            return Some(Service::Twitch);
        }
        if key.starts_with("sk_") {
            return Some(Service::Kick);
        }
        if key.starts_with("FB-") {
            return Some(Service::Facebook);
        }
        // YouTube: five groups of four letters/digits, e.g. "abcd-efgh-ijkl-mnop-qrst".
        let groups: Vec<&str> = key.split('-').collect();
        if groups.len() == 5
            && groups
                .iter()
                .all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Some(Service::YouTube);
        }
        None
    }
}

/// The RTMP server without a trailing slash, with Amazon IVS's `/app` added when it's missing.
///
/// IVS ingest (Kick and others, `*.live-video.net`) publishes on the `app` application. Some
/// dashboards show the server without it; FFmpeg would then read the stream key as the
/// application name and the server rejects the stream.
fn rtmp_base(server: &str) -> String {
    let server = server.trim_end_matches('/');
    let (_, rest) = server.split_once("://").unwrap_or(("", server));
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
    if host.to_ascii_lowercase().ends_with(".live-video.net") && path.trim_matches('/').is_empty() {
        format!("{server}/app")
    } else {
        server.to_owned()
    }
}

/// Transport, derived from the destination URL scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// RTMP or RTMPS (FLV; Enhanced RTMP for HEVC/AV1).
    Rtmp,
    Srt,
    Rist,
    /// WebRTC-HTTP ingestion.
    Whip,
}

impl Protocol {
    pub fn of(url: &str) -> Option<Self> {
        let scheme = url.split_once("://")?.0.to_ascii_lowercase();
        Some(match scheme.as_str() {
            "rtmp" | "rtmps" => Protocol::Rtmp,
            "srt" => Protocol::Srt,
            "rist" => Protocol::Rist,
            "http" | "https" => Protocol::Whip,
            _ => return None,
        })
    }

    /// FFmpeg muxer for this transport.
    pub fn format_name(self) -> &'static str {
        match self {
            Protocol::Rtmp => "flv",
            Protocol::Srt | Protocol::Rist => "mpegts",
            Protocol::Whip => "whip",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Rtmp => "RTMP",
            Protocol::Srt => "SRT",
            Protocol::Rist => "RIST",
            Protocol::Whip => "WHIP",
        }
    }

    /// Audio codec the transport needs.
    pub fn audio_codec(self) -> AudioCodec {
        match self {
            Protocol::Whip => AudioCodec::Opus,
            _ => AudioCodec::Aac,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamSettings {
    pub service: Service,
    pub server: String,
    /// Stream key. Never serialized: the app keeps it in encrypted storage.
    #[serde(skip)]
    pub key: String,
    pub codec: VideoCodec,
    /// `"auto"` or an FFmpeg encoder name.
    pub encoder: String,
    pub bitrate_kbps: u32,
    pub preset: Preset,
    pub keyframe_seconds: u32,
    pub audio_bitrate_kbps: u32,
    /// Audio track to send (0 = track 1).
    pub audio_track: u8,
    pub reconnect: bool,
    pub retry_delay_seconds: u32,
    pub max_retries: u32,
    /// Queued video beyond this is dropped (at keyframe boundaries).
    pub drop_threshold_ms: u32,
    /// Canvas to stream (`None` = the first canvas).
    pub canvas: Option<CanvasId>,
    /// Stream size and frame rate (half = every other canvas frame).
    pub size: OutputSize,
    pub half_fps: bool,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            service: Service::Custom,
            server: String::new(),
            key: String::new(),
            codec: VideoCodec::H264,
            encoder: "auto".into(),
            bitrate_kbps: 6_000,
            preset: Preset::Balanced,
            keyframe_seconds: 2,
            audio_bitrate_kbps: 160,
            audio_track: 0,
            reconnect: true,
            retry_delay_seconds: 2,
            max_retries: 25,
            drop_threshold_ms: 700,
            canvas: None,
            size: OutputSize::Canvas,
            half_fps: false,
        }
    }
}

impl StreamSettings {
    pub fn protocol(&self) -> Option<Protocol> {
        Protocol::of(self.server.trim())
    }

    /// Checks the settings before connecting; the message is shown to the user.
    pub fn validate(&self) -> Result<Protocol, String> {
        let server = self.server.trim();
        if server.is_empty() {
            return Err("Set a stream server in Settings → Stream".into());
        }
        let protocol = self.protocol().ok_or_else(|| {
            "The server must start with rtmp://, rtmps://, srt://, rist:// or https:// (WHIP)"
                .to_string()
        })?;
        if protocol == Protocol::Rtmp && self.key.trim().is_empty() {
            return Err("Enter your stream key in Settings → Stream".into());
        }
        if protocol == Protocol::Whip && self.codec != VideoCodec::H264 {
            return Err("WHIP (WebRTC) needs the H.264 video codec".into());
        }
        Ok(protocol)
    }

    /// Full destination URL, including the key where the protocol carries it in the URL.
    pub fn url(&self) -> String {
        let server = self.server.trim();
        let key = self.key.trim();
        match self.protocol() {
            Some(Protocol::Rtmp) if !key.is_empty() => {
                format!("{}/{}", rtmp_base(server), key)
            }
            Some(Protocol::Srt) if !key.is_empty() => {
                let sep = if server.contains('?') { '&' } else { '?' };
                format!("{server}{sep}streamid={}", percent_encode(key))
            }
            _ => server.to_owned(),
        }
    }

    /// Encoder settings for streaming: CBR, the transport's audio codec, one track.
    pub fn encoder_settings(&self) -> RecordingSettings {
        let protocol = self.protocol().unwrap_or(Protocol::Rtmp);
        RecordingSettings {
            codec: self.codec,
            encoder: self.encoder.clone(),
            rate_control: RateControl::Cbr,
            bitrate_kbps: self.bitrate_kbps.max(100),
            keyframe_seconds: self.keyframe_seconds.clamp(1, 4),
            preset: self.preset,
            audio_codec: protocol.audio_codec(),
            audio_bitrate_kbps: self.audio_bitrate_kbps,
            tracks: 1 << self.audio_track.min(5),
            source_tracks: false,
            canvas: self.canvas,
            size: self.size,
            half_fps: self.half_fps,
            ..Default::default()
        }
    }

    /// Delay before reconnect attempt `n` (1-based): exponential, capped at 60 s.
    pub fn retry_delay(&self, attempt: u32) -> std::time::Duration {
        let base = self.retry_delay_seconds.max(1) as u64;
        let secs = base.saturating_mul(1u64 << attempt.saturating_sub(1).min(16));
        std::time::Duration::from_secs(secs.min(60))
    }
}

/// `scheme://host[:port]/***`: hides keys, tokens, passwords and query strings in logs.
pub fn redact(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return "***".into();
    };
    let (authority, tail) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if tail.trim_matches('/').is_empty() {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}/***")
    }
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn file_names_carry_setup_and_canvas() {
        use chrono::TimeZone;
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 2, 18, 20, 5)
            .unwrap();
        assert_eq!(
            file_stem(DEFAULT_FILENAME, "Gaming", "Vertical", now),
            "Gaming - Vertical - Clutch 2026-12-02 18-20-05"
        );
        // Names can't break the path or the date codes.
        assert_eq!(
            file_stem(DEFAULT_FILENAME, "a/b: 100%", "Main", now),
            "a-b- 100% - Main - Clutch 2026-12-02 18-20-05"
        );
        // No setup name: no stray separators.
        assert_eq!(
            file_stem(DEFAULT_FILENAME, "", "Main", now),
            "Main - Clutch 2026-12-02 18-20-05"
        );
        assert_eq!(
            file_stem("{setup} - {canvas} - %Y", "Gaming", "", now),
            "Gaming - 2026"
        );
        assert_eq!(file_stem("{setup}", "", "", now), "Clutch");
        // An invalid date code doesn't panic.
        assert!(!file_stem("Clutch %Q", "", "", now).is_empty());
    }

    #[test]
    fn half_fps_never_drops_below_24() {
        assert!(halves(true, 60.0) && halves(true, 50.0) && halves(true, 48.0));
        assert!(!halves(true, 30.0) && !halves(true, 24.0));
        assert!(!halves(false, 60.0));
        assert_eq!(OutputSize::P720.format(true, 30.0).step, 1);
        assert_eq!(OutputSize::P720.format(true, 59.94).step, 2);
    }

    #[test]
    fn output_sizes_round_trip_in_settings() {
        let s = RecordingSettings {
            size: OutputSize::P720,
            half_fps: true,
            replay_size: OutputSize::P480,
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(
            json.contains("\"size\":\"720p\"") && json.contains("\"replay_size\":\"480p\""),
            "{json}"
        );
        let back: RecordingSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        let replay = s.for_replay();
        assert_eq!((replay.size, replay.half_fps), (OutputSize::P480, false));
        // Settings saved before these fields existed read as the canvas size.
        let old: RecordingSettings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.size, old.half_fps), (OutputSize::Canvas, false));
    }

    fn stream(server: &str, key: &str) -> StreamSettings {
        StreamSettings {
            server: server.into(),
            key: key.into(),
            ..Default::default()
        }
    }

    #[test]
    fn protocol_from_scheme() {
        assert_eq!(Protocol::of("rtmps://x/app"), Some(Protocol::Rtmp));
        assert_eq!(Protocol::of("SRT://x:9000"), Some(Protocol::Srt));
        assert_eq!(Protocol::of("rist://x:5000"), Some(Protocol::Rist));
        assert_eq!(Protocol::of("https://x/whip"), Some(Protocol::Whip));
        assert_eq!(Protocol::of("ftp://x"), None);
        assert_eq!(Protocol::of("live.twitch.tv"), None);
    }

    #[test]
    fn platform_presets() {
        assert_eq!(Service::Twitch.recommended_kbps(1920, 1080, 60.0), 6_000);
        assert_eq!(Service::Twitch.recommended_kbps(1920, 1080, 30.0), 4_500);
        assert_eq!(
            Service::Twitch.recommended_kbps(2560, 1440, 60.0),
            6_000,
            "capped"
        );
        assert_eq!(Service::YouTube.recommended_kbps(1920, 1080, 60.0), 9_000);
        assert_eq!(
            Service::YouTube.recommended_kbps(1080, 1920, 30.0),
            6_000,
            "vertical"
        );
        assert_eq!(Service::Kick.recommended_kbps(1920, 1080, 60.0), 8_000);
        assert_eq!(Service::Facebook.recommended_kbps(1280, 720, 30.0), 4_000);
        assert_eq!(Service::Rumble.recommended_kbps(1920, 1080, 60.0), 6_000);
        assert_eq!(Service::Rumble.recommended_kbps(1280, 720, 30.0), 3_000);
        assert_eq!(Service::TikTok.recommended_kbps(1080, 1920, 60.0), 2_500);
        assert_eq!(
            Service::Facebook.ceiling_kbps(1920, 1080, 60.0),
            Some(9_000)
        );
        assert_eq!(
            Service::Facebook.ceiling_kbps(1920, 1080, 30.0),
            Some(6_000)
        );
        assert_eq!(Service::Facebook.ceiling_kbps(1280, 720, 30.0), Some(4_000));
        for s in Service::PLATFORMS {
            assert!(s.key_page().is_some_and(|u| u.starts_with("https://")));
            // Every platform's range holds its table value.
            for (w, h, fps) in [(1920, 1080, 60.0), (1280, 720, 30.0), (2560, 1440, 60.0)] {
                let ceiling = s.ceiling_kbps(w, h, fps).unwrap();
                assert!(s.minimum_kbps(w, h, fps) <= s.recommended_kbps(w, h, fps));
                assert!(s.recommended_kbps(w, h, fps) <= ceiling, "{s:?} {w}x{h}");
                assert!(s.max_video_kbps().is_none_or(|max| ceiling <= max));
            }
        }
        assert_eq!(
            Service::YouTube.ceiling_kbps(1920, 1080, 60.0),
            Some(17_000)
        );
        assert_eq!(Service::YouTube.minimum_kbps(1080, 1920, 60.0), 6_000);
        assert_eq!(Service::Twitch.minimum_kbps(1920, 1080, 60.0), 4_500);
        assert_eq!(Service::Custom.ceiling_kbps(1920, 1080, 60.0), None);

        assert_eq!(
            Service::from_key("live_123456789_AbCdEf"),
            Some(Service::Twitch)
        );
        assert_eq!(Service::from_key(" sk_us-west-2_abc "), Some(Service::Kick));
        assert_eq!(Service::from_key("FB-123456789"), Some(Service::Facebook));
        assert_eq!(
            Service::from_key("ab12-cd34-ef56-gh78-ij90"),
            Some(Service::YouTube)
        );
        assert_eq!(Service::from_key("ab12-cd34-ef56"), None);
        assert_eq!(Service::from_key("rtmp://x/app"), None);
    }

    #[test]
    fn platforms_are_recognised_from_their_servers() {
        let from = Service::from_server;
        assert_eq!(
            from("rtmp://studio-rtmp.rumble.com/live"),
            Some(Service::Rumble)
        );
        assert_eq!(
            from("rtmp://rtmp.rumble.com:1935/live/"),
            Some(Service::Rumble)
        );
        assert_eq!(
            from("rtmp://push.live.tiktok.com/live"),
            Some(Service::TikTok)
        );
        assert_eq!(
            from("rtmps://live-api-s.facebook.com:443/rtmp/"),
            Some(Service::Facebook)
        );
        assert_eq!(from("rtmp://notrumble.com/live"), None);
        assert_eq!(from("rtmp://live.twitch.tv/tiktok.com"), None);
        assert_eq!(from(""), None);
    }

    #[test]
    fn amazon_ivs_servers_get_their_app_path() {
        let kick = "rtmps://fa723fc1b171.global-contribute.live-video.net";
        let want = "rtmps://fa723fc1b171.global-contribute.live-video.net/app/sk_us-west-2_x";
        // As some dashboards show it (no application), with and without a slash or port.
        assert_eq!(stream(kick, "sk_us-west-2_x").url(), want);
        assert_eq!(stream(&format!("{kick}/"), "sk_us-west-2_x").url(), want);
        assert_eq!(
            stream(&format!("{kick}:443/"), "sk_us-west-2_x").url(),
            "rtmps://fa723fc1b171.global-contribute.live-video.net:443/app/sk_us-west-2_x"
        );
        // Already complete: unchanged.
        assert_eq!(
            stream(&format!("{kick}/app/"), "sk_us-west-2_x").url(),
            want
        );
        assert_eq!(
            stream(Service::Kick.default_server(), "sk_us-west-2_x").url(),
            want
        );
        // Other hosts without a path are left alone.
        assert_eq!(
            stream("rtmp://example.com/", "k").url(),
            "rtmp://example.com/k"
        );
    }

    #[test]
    fn urls_carry_the_key() {
        assert_eq!(stream("rtmp://h/app/", "k1").url(), "rtmp://h/app/k1");
        assert_eq!(stream("rtmp://h/app", "k1").url(), "rtmp://h/app/k1");
        assert_eq!(
            stream("srt://h:9000", "#!::r=live/x").url(),
            "srt://h:9000?streamid=%23%21%3A%3Ar%3Dlive%2Fx"
        );
        assert_eq!(
            stream("srt://h:9000?latency=2000", "id").url(),
            "srt://h:9000?latency=2000&streamid=id"
        );
        // WHIP sends the key as a bearer token, not in the URL.
        assert_eq!(stream("https://h/whip", "tok").url(), "https://h/whip");
    }

    #[test]
    fn redaction_hides_secrets() {
        assert_eq!(
            redact("rtmp://live.twitch.tv/app/live_123_abc"),
            "rtmp://live.twitch.tv/***"
        );
        assert_eq!(redact("srt://h:9000?streamid=secret"), "srt://h:9000/***");
        assert_eq!(redact("rtmp://user:pw@h:1935/app/k"), "rtmp://h:1935/***");
        assert_eq!(redact("https://h"), "https://h");
        assert_eq!(redact("garbage"), "***");
    }

    #[test]
    fn validation() {
        assert!(stream("", "k").validate().is_err());
        assert!(stream("rtmp://h/app", "").validate().is_err());
        assert_eq!(stream("rtmp://h/app", "k").validate(), Ok(Protocol::Rtmp));
        assert_eq!(stream("srt://h:1", "").validate(), Ok(Protocol::Srt));
        let mut whip = stream("https://h/whip", "");
        whip.codec = VideoCodec::Av1;
        assert!(whip.validate().is_err());
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let s = StreamSettings::default();
        let secs: Vec<u64> = (1..=7).map(|n| s.retry_delay(n).as_secs()).collect();
        assert_eq!(secs, [2, 4, 8, 16, 32, 60, 60]);
    }

    #[test]
    fn key_is_never_serialized() {
        let s = stream("rtmp://h/app", "secret-key");
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("secret-key"));
    }

    #[test]
    fn a_source_keeps_its_size_or_shrinks() {
        use SourceSize::*;
        assert_eq!(Own.of(1920, 1080, 4096), (1920, 1080));
        assert_eq!(Own.of(1281, 721, 4096), (1280, 720), "even sides");
        assert_eq!(P720.of(1920, 1080, 4096), (1280, 720));
        assert_eq!(P720.of(1080, 1920, 4096), (720, 1280), "a phone's picture");
        assert_eq!(P1080.of(640, 480, 4096), (640, 480), "never enlarged");
        assert_eq!(Own.of(5120, 1440, 4096), (4096, 1152), "too wide for H.264");
        assert_eq!(Own.of(5120, 1440, 8192), (5120, 1440));
    }

    #[test]
    fn older_settings_keep_the_source_recording_defaults() {
        let old: RecordingSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, RecordingSettings::default());
        assert_eq!(old.source_size, SourceSize::Own);
        assert!(old.source_full_mix);
    }
}
