//! Performance profiles: the settings that decide what recording, the replay buffer and
//! streaming cost a game, as named sets, and a recommendation for this PC.

use crate::settings::Settings;
use estream_core::SourceId;
use estream_media::speed::EncoderSpeed;
use estream_media::{OutputSize, Preset, RateControl, VideoCodec, encode};
use estream_project::SourceDef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    LowEnd,
    Gaming,
    Balanced,
    Quality,
}

impl Profile {
    pub const ALL: [Profile; 4] = [
        Profile::LowEnd,
        Profile::Gaming,
        Profile::Balanced,
        Profile::Quality,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Profile::LowEnd => "Low-end PC",
            Profile::Gaming => "Gaming",
            Profile::Balanced => "Balanced",
            Profile::Quality => "Quality",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The next profile that costs the game less.
    pub fn lighter(self) -> Option<Profile> {
        match self {
            Profile::LowEnd => None,
            Profile::Gaming => Some(Profile::LowEnd),
            Profile::Balanced => Some(Profile::Gaming),
            Profile::Quality => Some(Profile::Balanced),
        }
    }

    /// The size and frame rate this profile encodes every output at.
    pub fn output(self) -> (OutputSize, bool) {
        match self {
            Profile::LowEnd => (OutputSize::P720, true),
            _ => (OutputSize::Canvas, false),
        }
    }
}

/// The variable that makes the hardware probe report another PC, for testing, e.g.
/// `cores=2,memory=4,no-hw-encoders,igpu`.
pub const SIMULATE_VAR: &str = "CLUTCH_SIMULATE_HW";

/// Hardware to report instead of this PC's (from [`SIMULATE_VAR`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Simulated {
    pub cores: Option<usize>,
    pub memory_gb: Option<f64>,
    pub no_hw_encoders: bool,
    /// Report the GPU as integrated.
    pub igpu: bool,
    /// The hardware encoder's speed at the Balanced preset (1080p frames a second, one session)
    /// instead of a measured one, and how many encoder engines the GPU has.
    pub encoder_fps: Option<u32>,
    pub engines: Option<u32>,
}

impl Simulated {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut s = Self::default();
        let mut any = false;
        for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            any = true;
            match part.split_once('=') {
                Some(("cores", v)) => s.cores = v.trim().parse().ok().filter(|n| *n > 0),
                Some(("memory", v)) => s.memory_gb = v.trim().parse().ok().filter(|g| *g > 0.0),
                Some(("encoder-fps", v)) => {
                    s.encoder_fps = v.trim().parse().ok().filter(|f| *f > 0);
                }
                Some(("engines", v)) => s.engines = v.trim().parse().ok().filter(|n| *n > 0),
                None if part == "no-hw-encoders" => s.no_hw_encoders = true,
                None if part == "igpu" => s.igpu = true,
                _ => tracing::warn!(part, "unknown {SIMULATE_VAR} entry"),
            }
        }
        any.then_some(s)
    }

    pub fn from_env() -> Option<Self> {
        Self::parse(&std::env::var(SIMULATE_VAR).ok()?)
    }

    /// The simulated speeds of `encoder` (`None` without `encoder-fps`), with the presets as far
    /// apart as NVIDIA's are.
    pub fn speeds(&self, encoder: &str) -> Option<Vec<EncoderSpeed>> {
        let balanced = self.encoder_fps?;
        let engines = self.engines.unwrap_or(1);
        let speed = |preset, single: u32| EncoderSpeed {
            encoder: encoder.to_owned(),
            preset,
            single,
            pair: single * engines.min(2),
        };
        Some(vec![
            speed(Preset::Performance, balanced * 5 / 2),
            speed(Preset::Balanced, balanced),
            speed(Preset::Quality, (balanced * 4 / 5).max(1)),
        ])
    }
}

/// What Clutch could find out about this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    /// The GPU's name, as the renderer reports it.
    pub gpu: String,
    /// The renderer runs on an integrated GPU.
    pub integrated: bool,
    pub cores: usize,
    pub memory_bytes: Option<u64>,
    /// The hardware H.264 encoder that opens, e.g. "NVIDIA NVENC H.264".
    pub hw_h264: Option<String>,
    /// Whether the GPU of `hw_h264` also encodes HEVC and AV1 (another GPU in the PC may).
    pub hw_hevc: bool,
    pub hw_av1: bool,
    /// On a hybrid laptop (the integrated GPU drives the screen and a discrete GPU is there):
    /// the integrated GPU's H.264 and HEVC encoders, which leave the discrete GPU to the game.
    pub igpu_h264: Option<&'static str>,
    pub igpu_hevc: Option<&'static str>,
    /// Reported from [`SIMULATE_VAR`] instead of probed.
    pub simulated: bool,
}

impl Hardware {
    /// Probes the encoders (opening each once; cached afterwards) and the machine, or
    /// reports the simulated PC when [`SIMULATE_VAR`] is set.
    pub fn probe(gpu: &str, integrated: bool, gpus: &[estream_gpu::GpuInfo]) -> Self {
        let hardware = |codec| encode::available(codec).into_iter().find(|e| e.hardware);
        let igpu = hybrid_igpu(gpus);
        let on_igpu = |codec| {
            let vendor = igpu?;
            encode::available(codec)
                .into_iter()
                .find(|e| e.hardware && encode::vendor(e.name) == Some(vendor))
                .map(|e| e.name)
        };
        let h264 = hardware(VideoCodec::H264);
        let same_gpu = |codec| on_same_gpu(h264.as_ref(), &encode::available(codec));
        let probed = Self {
            gpu: gpu.to_owned(),
            integrated,
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            memory_bytes: estream_health::system::total_memory(),
            hw_h264: h264.as_ref().map(|e| e.label.to_owned()),
            hw_hevc: same_gpu(VideoCodec::Hevc),
            hw_av1: same_gpu(VideoCodec::Av1),
            igpu_h264: on_igpu(VideoCodec::H264),
            igpu_hevc: on_igpu(VideoCodec::Hevc),
            simulated: false,
        };
        match Simulated::from_env() {
            Some(sim) => {
                let hw = probed.simulate(&sim);
                tracing::warn!(summary = %hw.summary(), "simulated hardware ({SIMULATE_VAR})");
                hw
            }
            None => probed,
        }
    }

    /// This PC as `sim` describes it.
    pub fn simulate(mut self, sim: &Simulated) -> Self {
        if let Some(cores) = sim.cores {
            self.cores = cores;
        }
        if let Some(gb) = sim.memory_gb {
            self.memory_bytes = Some((gb * 1024.0 * 1024.0 * 1024.0) as u64);
        }
        if sim.no_hw_encoders {
            self.hw_h264 = None;
            self.hw_hevc = false;
            self.hw_av1 = false;
        }
        self.integrated |= sim.igpu;
        self.simulated = true;
        self
    }

    fn memory_gb(&self) -> Option<f64> {
        self.memory_bytes
            .map(|b| b as f64 / (1024.0 * 1024.0 * 1024.0))
    }

    /// One line for the Performance page, e.g. "NVIDIA … · NVENC (H.264, HEVC, AV1) · 16
    /// cores · 32 GB".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.simulated {
            parts.push("Simulated hardware".to_owned());
        }
        if !self.gpu.is_empty() {
            parts.push(if self.integrated {
                format!("{} (integrated)", self.gpu)
            } else {
                self.gpu.clone()
            });
        }
        match &self.hw_h264 {
            Some(name) => {
                let family = name.trim_end_matches(" H.264");
                let mut codecs = vec!["H.264"];
                if self.hw_hevc {
                    codecs.push("HEVC");
                }
                if self.hw_av1 {
                    codecs.push("AV1");
                }
                parts.push(format!("{family} ({})", codecs.join(", ")));
            }
            None => parts.push("no hardware encoder".to_owned()),
        }
        parts.push(format!("{} cores", self.cores));
        if let Some(gb) = self.memory_gb() {
            parts.push(format!("{} GB memory", gb.round() as u64));
        }
        parts.join(" · ")
    }

    /// Why the recommendation is what it is, when the PC holds it back.
    pub fn warning(&self) -> Option<String> {
        if self.hw_h264.is_none() {
            return Some(
                "No hardware encoder was found, so encoding runs on the CPU and games will lose \
                 frames while you record or stream. Updating your graphics driver may help."
                    .to_owned(),
            );
        }
        if self.memory_gb().is_some_and(|gb| gb < 8.0) {
            return Some("This PC has little memory, so the clip buffer is kept short.".to_owned());
        }
        None
    }
}

/// Whether one of `others` runs on the same GPU as the hardware encoder `first`.
fn on_same_gpu(first: Option<&encode::EncoderInfo>, others: &[encode::EncoderInfo]) -> bool {
    first.is_some_and(|f| {
        others
            .iter()
            .any(|e| e.hardware && encode::vendor(e.name) == encode::vendor(f.name))
    })
}

/// On a hybrid laptop, the vendor id of the integrated GPU that drives the main screen.
fn hybrid_igpu(gpus: &[estream_gpu::GpuInfo]) -> Option<u32> {
    let igpu = gpus
        .iter()
        .find(|g| g.integrated && g.main_display && !g.software)?;
    gpus.iter()
        .any(|g| !g.integrated && !g.software)
        .then_some(igpu.vendor)
}

/// The profile Optimize picks. Quality is never picked automatically: it trades encoder
/// headroom for picture quality, and the point of optimizing is to leave the game alone.
///
/// Low-end PC: no hardware encoder and 4 cores or fewer (the CPU encodes next to the game),
/// under 8 GB of memory, or only an integrated GPU too old to encode HEVC (its media engine
/// is a generation or more behind). Other weak PCs get Gaming.
pub fn recommend(hw: &Hardware) -> Profile {
    let no_hw = hw.hw_h264.is_none();
    let little_memory = hw.memory_gb().is_some_and(|gb| gb < 8.0);
    let old_igpu = hw.integrated && !hw.hw_hevc;
    if (no_hw && hw.cores <= 4) || little_memory || old_igpu {
        Profile::LowEnd
    } else if no_hw || hw.cores < 4 {
        Profile::Gaming
    } else {
        Profile::Balanced
    }
}

/// Upload kept free for the game, voice chat and swings in the connection (kb/s).
const UPLOAD_RESERVE_KBPS: f64 = 1_500.0;
/// Share of the measured upload the streams may use.
const UPLOAD_SHARE: f64 = 0.75;
/// No stream bitrate is set below this.
pub const FLOOR_KBPS: u32 = 1_500;

/// What a stream destination needs, for [`budget`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamNeed {
    pub service: estream_media::Service,
    pub enabled: bool,
    pub current_kbps: u32,
    pub audio_kbps: u32,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

/// What set a destination's bitrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Its share of the measured upload.
    Upload,
    /// The platform's ceiling for the canvas.
    Platform,
    /// A custom server keeps its bitrate when the upload has room for it.
    Kept,
}

/// A destination's bitrate from the upload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitrateFit {
    pub kbps: u32,
    pub limit: Limit,
    /// The share is below what the canvas needs for a clear picture on the platform.
    pub short: bool,
}

/// Fits each enabled destination's video bitrate into the measured upload: the lower of 75%
/// of it and all but 1.5 Mb/s, split evenly, less each destination's audio; never above the
/// platform's ceiling or below [`FLOOR_KBPS`]. A custom server is only ever lowered.
/// Disabled destinations get `None` (they keep their bitrate).
pub fn budget(upload_kbps: f64, needs: &[StreamNeed]) -> Vec<Option<BitrateFit>> {
    let usable = (upload_kbps * UPLOAD_SHARE).min(upload_kbps - UPLOAD_RESERVE_KBPS);
    let enabled = needs.iter().filter(|n| n.enabled).count().max(1);
    let share = usable / enabled as f64;
    needs
        .iter()
        .map(|n| {
            if !n.enabled {
                return None;
            }
            let room = (share - n.audio_kbps as f64).max(0.0) as u32;
            let (ceiling, at_ceiling) = match n.service.ceiling_kbps(n.width, n.height, n.fps) {
                Some(c) => (c, Limit::Platform),
                None => (n.current_kbps, Limit::Kept),
            };
            let (kbps, limit) = if room >= ceiling {
                (ceiling, at_ceiling)
            } else {
                (room.max(FLOOR_KBPS), Limit::Upload)
            };
            let short = room < n.service.minimum_kbps(n.width, n.height, n.fps);
            Some(BitrateFit { kbps, limit, short })
        })
        .collect()
}

/// A video bitrate that fits what a struggling stream actually got through: 85% of the rate
/// sent, less audio, rounded down to 100 kb/s. `None` when that isn't below the current one.
pub fn fit_to_sent(sent_kbps: f64, current_kbps: u32, audio_kbps: u32) -> Option<u32> {
    let kbps = ((sent_kbps.max(0.0) * 0.85) as u32).saturating_sub(audio_kbps) / 100 * 100;
    let kbps = kbps.max(FLOOR_KBPS);
    (kbps < current_kbps).then_some(kbps)
}

/// A destination's settings a profile covers.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamCovered {
    pub encoder: String,
    pub preset: Preset,
    pub kbps: u32,
    pub size: OutputSize,
    pub half_fps: bool,
}

/// The settings a profile covers, as they are now or as a profile would set them.
#[derive(Clone, Debug, PartialEq)]
pub struct Covered {
    pub rec_codec: VideoCodec,
    pub rec_encoder: String,
    pub rec_rate: RateControl,
    pub rec_quality: u32,
    pub rec_preset: Preset,
    pub rec_size: OutputSize,
    pub rec_half_fps: bool,
    pub replay_size: OutputSize,
    pub replay_half_fps: bool,
    pub clip_buffer: u32,
    /// The preview's frame rate while live or recording (0 = the canvas rate).
    pub preview_live_fps: u32,
    pub streams: Vec<StreamCovered>,
}

/// The Low-end PC profile draws the preview at this rate while live or recording.
pub const LOW_END_PREVIEW_FPS: u32 = 15;

impl Covered {
    pub fn read(s: &Settings) -> Self {
        let r = &s.recording;
        Self {
            rec_codec: r.codec,
            rec_encoder: r.encoder.clone(),
            rec_rate: r.rate_control,
            rec_quality: r.quality,
            rec_preset: r.preset,
            rec_size: r.size,
            rec_half_fps: r.half_fps,
            replay_size: r.replay_size,
            replay_half_fps: r.replay_half_fps,
            clip_buffer: s.clips.buffer_seconds,
            preview_live_fps: s.preview_live_fps,
            streams: s
                .destinations
                .iter()
                .map(|d| StreamCovered {
                    encoder: d.stream.encoder.clone(),
                    preset: d.stream.preset,
                    kbps: d.stream.bitrate_kbps,
                    size: d.stream.size,
                    half_fps: d.stream.half_fps,
                })
                .collect(),
        }
    }

    pub fn write(&self, s: &mut Settings) {
        let r = &mut s.recording;
        r.codec = self.rec_codec;
        r.encoder = self.rec_encoder.clone();
        r.rate_control = self.rec_rate;
        r.quality = self.rec_quality;
        r.preset = self.rec_preset;
        r.size = self.rec_size;
        r.half_fps = self.rec_half_fps;
        r.replay_size = self.replay_size;
        r.replay_half_fps = self.replay_half_fps;
        s.clips.buffer_seconds = self.clip_buffer;
        s.preview_live_fps = self.preview_live_fps;
        for (d, c) in s.destinations.iter_mut().zip(&self.streams) {
            d.stream.encoder = c.encoder.clone();
            d.stream.preset = c.preset;
            d.stream.bitrate_kbps = c.kbps;
            d.stream.size = c.size;
            d.stream.half_fps = c.half_fps;
        }
    }

    /// `profile` applied over `self`. `bitrates` holds each destination's recommended bitrate
    /// at the profile's output size (`None` keeps the current one, e.g. for a custom server).
    pub fn with_profile(&self, profile: Profile, hw: &Hardware, bitrates: &[Option<u32>]) -> Self {
        // Low-end PC uses the fastest preset too; its savings come from encoding 720p at
        // half the fps, which also suits the software encoder (it has no presets).
        let (quality, preset, buffer) = match profile {
            Profile::LowEnd => (23, Preset::Performance, 30),
            Profile::Gaming => (23, Preset::Performance, 60),
            Profile::Balanced => (20, Preset::Balanced, 120),
            Profile::Quality => (18, Preset::Quality, 120),
        };
        let (size, half_fps) = profile.output();
        // HEVC records smaller files at the same quality, when the GPU encodes it.
        let codec = if profile == Profile::Quality && hw.hw_hevc {
            VideoCodec::Hevc
        } else {
            VideoCodec::H264
        };
        let small_memory = hw.memory_gb().is_some_and(|gb| gb < 8.0);
        // On a hybrid laptop the integrated GPU encodes, so the game keeps the discrete one.
        let igpu = match codec {
            VideoCodec::Hevc => hw.igpu_hevc,
            _ => hw.igpu_h264,
        };
        let rec_encoder = igpu.unwrap_or("auto").to_owned();
        let stream_encoder = hw.igpu_h264.unwrap_or("auto");
        Self {
            rec_codec: codec,
            rec_encoder,
            rec_rate: RateControl::ConstantQuality,
            rec_quality: quality,
            rec_preset: preset,
            rec_size: size,
            rec_half_fps: half_fps,
            replay_size: size,
            replay_half_fps: half_fps,
            clip_buffer: if small_memory { buffer.min(60) } else { buffer },
            preview_live_fps: if profile == Profile::LowEnd {
                LOW_END_PREVIEW_FPS
            } else {
                0
            },
            streams: self
                .streams
                .iter()
                .enumerate()
                .map(|(i, c)| StreamCovered {
                    encoder: stream_encoder.to_owned(),
                    preset,
                    kbps: bitrates.get(i).copied().flatten().unwrap_or(c.kbps),
                    size,
                    half_fps,
                })
                .collect(),
        }
    }

    /// The profile these settings match (bitrates aside), or `None` for custom settings.
    pub fn profile(&self, hw: &Hardware) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| {
            let t = self.with_profile(*p, hw, &[]);
            // Before the probe finishes, Quality's codec isn't known; HEVC counts too.
            let codec = self.rec_codec == t.rec_codec
                || (*p == Profile::Quality && self.rec_codec == VideoCodec::Hevc);
            // Little memory shortens the longer buffers to 60 s.
            let buffer = self.clip_buffer == t.clip_buffer
                || (*p != Profile::LowEnd && self.clip_buffer == 60);
            let streams = self.streams.iter().zip(&t.streams).all(|(a, b)| {
                a.encoder == b.encoder
                    && a.preset == b.preset
                    && a.size == b.size
                    && a.half_fps == b.half_fps
            });
            codec
                && buffer
                && streams
                && self.rec_encoder == t.rec_encoder
                && self.rec_rate == t.rec_rate
                && self.rec_quality == t.rec_quality
                && self.rec_preset == t.rec_preset
                && self.rec_size == t.rec_size
                && self.rec_half_fps == t.rec_half_fps
                && self.replay_size == t.replay_size
                && self.replay_half_fps == t.replay_half_fps
                && self.preview_live_fps == t.preview_live_fps
        })
    }

    /// Whether only the stream bitrates differ, if anything.
    pub fn same_but_bitrates(&self, other: &Covered) -> bool {
        let mut other = other.clone();
        for (o, s) in other.streams.iter_mut().zip(&self.streams) {
            o.kbps = s.kbps;
        }
        *self == other
    }

    /// What changes from `self` to `to`, one line each ("Recording quality: 22 → 20").
    /// `notes` adds a reason to each destination's bitrate line ("limited by your upload").
    pub fn changes(&self, to: &Covered, names: &[String], notes: &[Option<&str>]) -> Vec<String> {
        let mut out = Vec::new();
        let mut line = |what: &str, a: String, b: String| {
            if a != b {
                out.push(format!("{what}: {a} → {b}"));
            }
        };
        line(
            "Recording codec",
            self.rec_codec.label().into(),
            to.rec_codec.label().into(),
        );
        line(
            "Recording encoder",
            encoder_label(&self.rec_encoder),
            encoder_label(&to.rec_encoder),
        );
        line(
            "Recording rate control",
            rate_label(self.rec_rate),
            rate_label(to.rec_rate),
        );
        line(
            "Recording quality",
            self.rec_quality.to_string(),
            to.rec_quality.to_string(),
        );
        line(
            "Recording preset",
            preset_label(self.rec_preset),
            preset_label(to.rec_preset),
        );
        line(
            "Recording size",
            self.rec_size.label().into(),
            to.rec_size.label().into(),
        );
        line(
            "Recording frame rate",
            fps_label(self.rec_half_fps),
            fps_label(to.rec_half_fps),
        );
        line(
            "Replay buffer size",
            self.replay_size.label().into(),
            to.replay_size.label().into(),
        );
        line(
            "Replay buffer frame rate",
            fps_label(self.replay_half_fps),
            fps_label(to.replay_half_fps),
        );
        line(
            "Clip buffer",
            format!("{} s", self.clip_buffer),
            format!("{} s", to.clip_buffer),
        );
        line(
            "Preview while live or recording",
            preview_label(self.preview_live_fps),
            preview_label(to.preview_live_fps),
        );
        for (i, (a, b)) in self.streams.iter().zip(&to.streams).enumerate() {
            let name = names.get(i).map_or("Stream", String::as_str);
            line(
                &format!("{name} encoder"),
                encoder_label(&a.encoder),
                encoder_label(&b.encoder),
            );
            line(
                &format!("{name} preset"),
                preset_label(a.preset),
                preset_label(b.preset),
            );
            line(
                &format!("{name} size"),
                a.size.label().into(),
                b.size.label().into(),
            );
            line(
                &format!("{name} frame rate"),
                fps_label(a.half_fps),
                fps_label(b.half_fps),
            );
            if a.kbps != b.kbps {
                line(
                    &format!("{name} bitrate"),
                    format!("{} kbps", a.kbps),
                    match notes.get(i).copied().flatten() {
                        Some(note) => format!("{} kbps ({note})", b.kbps),
                        None => format!("{} kbps", b.kbps),
                    },
                );
            }
        }
        out
    }
}

fn fps_label(half: bool) -> String {
    if half { "Half" } else { "Canvas frame rate" }.to_owned()
}

fn preview_label(fps: u32) -> String {
    if fps == 0 {
        "Canvas frame rate".to_owned()
    } else {
        format!("{fps} fps")
    }
}

/// A heavier feature in the current setup that the Low-end PC profile offers to lighten.
/// Never applied without the user ticking it.
#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    /// Strong noise suppression (a neural model) on these sources → Light.
    LightNoise(Vec<(SourceId, String)>),
    /// Browser sources drawing above 30 fps → 30.
    BrowserFps(Vec<(SourceId, String)>),
}

/// Browser sources above this frame rate are suggested to come down to it.
pub const BROWSER_FPS: i64 = 30;

impl Suggestion {
    pub fn text(&self) -> String {
        let (what, list) = match self {
            Suggestion::LightNoise(s) => ("Strong noise suppression → Light", s),
            Suggestion::BrowserFps(s) => ("Browser sources at 30 fps", s),
        };
        let names: Vec<&str> = list.iter().map(|(_, n)| n.as_str()).collect();
        format!("{what} ({})", names.join(", "))
    }

    /// The commands that make the change.
    pub fn commands(&self, sources: &[SourceDef]) -> Vec<estream_engine::Command> {
        use estream_engine::Command;
        use estream_engine::audio_engine::filters::NOISE_LIGHT;
        let find = |id: &SourceId| sources.iter().find(|s| s.id == *id);
        match self {
            Suggestion::LightNoise(list) => list
                .iter()
                .filter_map(|(id, _)| find(id))
                .map(|s| {
                    let mut audio = s.audio.clone();
                    for f in audio
                        .filters
                        .iter_mut()
                        .filter(|f| f.kind == "noise_suppression")
                    {
                        if !f.settings.is_object() {
                            f.settings = serde_json::json!({});
                        }
                        f.settings["strength"] = serde_json::json!(NOISE_LIGHT);
                    }
                    Command::UpdateSourceAudio {
                        source: s.id,
                        audio,
                    }
                })
                .collect(),
            Suggestion::BrowserFps(list) => list
                .iter()
                .filter_map(|(id, _)| find(id))
                .map(|s| {
                    let mut settings = s.settings.clone();
                    if !settings.is_object() {
                        settings = serde_json::json!({});
                    }
                    settings["fps"] = serde_json::json!(BROWSER_FPS);
                    Command::SetSourceSettings {
                        source: s.id,
                        settings,
                    }
                })
                .collect(),
        }
    }
}

/// What in `sources` the Low-end PC profile offers to lighten.
pub fn suggestions(sources: &[SourceDef]) -> Vec<Suggestion> {
    use estream_engine::audio_engine::filters::NOISE_STRONG;
    let strong: Vec<(SourceId, String)> = sources
        .iter()
        .filter(|s| {
            s.audio.filters.iter().any(|f| {
                f.enabled
                    && f.kind == "noise_suppression"
                    && f.settings["strength"].as_f64().unwrap_or(0.0) >= NOISE_STRONG as f64
            })
        })
        .map(|s| (s.id, s.name.clone()))
        .collect();
    // A browser source without a saved rate draws at its default (30).
    let fast: Vec<(SourceId, String)> = sources
        .iter()
        .filter(|s| {
            s.kind == "browser" && s.settings["fps"].as_i64().is_some_and(|f| f > BROWSER_FPS)
        })
        .map(|s| (s.id, s.name.clone()))
        .collect();
    let mut out = Vec::new();
    if !strong.is_empty() {
        out.push(Suggestion::LightNoise(strong));
    }
    if !fast.is_empty() {
        out.push(Suggestion::BrowserFps(fast));
    }
    out
}

fn encoder_label(name: &str) -> String {
    if name == "auto" {
        "Automatic".to_owned()
    } else {
        encode::label(name).unwrap_or(name).to_owned()
    }
}

fn rate_label(r: RateControl) -> String {
    match r {
        RateControl::Cbr => "Constant bitrate",
        RateControl::Vbr => "Variable bitrate",
        RateControl::ConstantQuality => "Constant quality",
    }
    .to_owned()
}

fn preset_label(p: Preset) -> String {
    match p {
        Preset::Performance => "Performance",
        Preset::Balanced => "Balanced",
        Preset::Quality => "Quality",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(hw_encoder: bool, cores: usize, gb: u64) -> Hardware {
        Hardware {
            gpu: "Test GPU".into(),
            cores,
            memory_bytes: Some(gb * 1024 * 1024 * 1024),
            hw_h264: hw_encoder.then(|| "NVIDIA NVENC H.264".to_owned()),
            hw_hevc: hw_encoder,
            hw_av1: hw_encoder,
            ..Default::default()
        }
    }

    /// An integrated GPU whose media engine encodes H.264 but not HEVC (older Intel UHD).
    fn old_laptop(cores: usize, gb: u64) -> Hardware {
        Hardware {
            integrated: true,
            hw_h264: Some("Intel QuickSync H.264".into()),
            hw_hevc: false,
            hw_av1: false,
            ..pc(true, cores, gb)
        }
    }

    fn covered(streams: usize) -> Covered {
        Covered {
            rec_codec: VideoCodec::H264,
            rec_encoder: "h264_nvenc".into(),
            rec_rate: RateControl::Cbr,
            rec_quality: 22,
            rec_preset: Preset::Balanced,
            rec_size: OutputSize::Canvas,
            rec_half_fps: false,
            replay_size: OutputSize::Canvas,
            replay_half_fps: false,
            clip_buffer: 120,
            preview_live_fps: 0,
            streams: vec![
                StreamCovered {
                    encoder: "auto".into(),
                    preset: Preset::Balanced,
                    kbps: 6000,
                    size: OutputSize::Canvas,
                    half_fps: false,
                };
                streams
            ],
        }
    }

    #[test]
    fn recommendation_follows_the_hardware() {
        assert_eq!(recommend(&pc(true, 16, 32)), Profile::Balanced);
        assert_eq!(recommend(&pc(false, 16, 32)), Profile::Gaming);
        assert_eq!(recommend(&pc(true, 2, 32)), Profile::Gaming);
        assert!(pc(false, 8, 16).warning().is_some());
        assert!(pc(true, 8, 16).warning().is_none());
    }

    #[test]
    fn no_hardware_encoder_and_few_cores_is_low_end() {
        assert_eq!(recommend(&pc(false, 4, 16)), Profile::LowEnd);
        assert_eq!(recommend(&pc(false, 2, 16)), Profile::LowEnd);
        // More cores can carry the software encoder at Gaming.
        assert_eq!(recommend(&pc(false, 6, 16)), Profile::Gaming);
    }

    #[test]
    fn little_memory_is_low_end() {
        assert_eq!(recommend(&pc(true, 8, 4)), Profile::LowEnd);
        assert_eq!(recommend(&pc(true, 16, 6)), Profile::LowEnd);
        assert_eq!(recommend(&pc(true, 8, 8)), Profile::Balanced);
    }

    #[test]
    fn old_integrated_gpu_is_low_end() {
        // The spec's old laptop: 4 cores, 8 GB, only an integrated GPU without HEVC.
        assert_eq!(recommend(&old_laptop(4, 8)), Profile::LowEnd);
        // A current integrated GPU (HEVC encode) on a decent laptop isn't.
        let current = Hardware {
            hw_hevc: true,
            ..old_laptop(8, 16)
        };
        assert_eq!(recommend(&current), Profile::Balanced);
        // A discrete GPU without HEVC isn't held back by the integrated rule.
        let discrete = Hardware {
            integrated: false,
            ..old_laptop(8, 16)
        };
        assert_eq!(recommend(&discrete), Profile::Balanced);
    }

    #[test]
    fn low_end_is_lighter_than_gaming() {
        let hw = pc(true, 16, 32);
        let l = covered(1).with_profile(Profile::LowEnd, &hw, &[]);
        let g = covered(1).with_profile(Profile::Gaming, &hw, &[]);
        assert_eq!((l.rec_size, l.rec_half_fps), (OutputSize::P720, true));
        assert_eq!((l.replay_size, l.replay_half_fps), (OutputSize::P720, true));
        assert_eq!(
            (l.streams[0].size, l.streams[0].half_fps),
            (OutputSize::P720, true)
        );
        assert_eq!(l.clip_buffer, 30);
        assert_eq!(l.preview_live_fps, LOW_END_PREVIEW_FPS);
        assert_eq!(l.rec_preset, Preset::Performance);
        assert_eq!((g.rec_size, g.preview_live_fps), (OutputSize::Canvas, 0));
        assert_eq!(Profile::Gaming.lighter(), Some(Profile::LowEnd));
        assert_eq!(Profile::LowEnd.lighter(), None);
    }

    #[test]
    fn hand_changed_sizes_are_custom() {
        let hw = pc(true, 16, 32);
        let mut gaming = covered(1).with_profile(Profile::Gaming, &hw, &[]);
        assert_eq!(gaming.profile(&hw), Some(Profile::Gaming));
        gaming.streams[0].size = OutputSize::P480;
        assert_eq!(gaming.profile(&hw), None);
        let mut low = covered(1).with_profile(Profile::LowEnd, &hw, &[]);
        low.preview_live_fps = 0;
        assert_eq!(low.profile(&hw), None);
    }

    #[test]
    fn low_end_lists_the_size_and_preview_changes() {
        let hw = pc(true, 16, 32);
        let now = covered(1);
        let to = now.with_profile(Profile::LowEnd, &hw, &[Some(3_000)]);
        let lines = now.changes(&to, &["Twitch".into()], &[]);
        for expected in [
            "Recording size: Same as canvas → 720p",
            "Recording frame rate: Canvas frame rate → Half",
            "Preview while live or recording: Canvas frame rate → 15 fps",
            "Twitch size: Same as canvas → 720p",
            "Twitch bitrate: 6000 kbps → 3000 kbps",
            "Clip buffer: 120 s → 30 s",
        ] {
            assert!(
                lines.contains(&expected.to_owned()),
                "{expected}: {lines:?}"
            );
        }
    }

    #[test]
    fn simulated_hardware_overrides_the_probe() {
        let sim = Simulated::parse("cores=2, memory=4,no-hw-encoders,igpu").unwrap();
        assert_eq!(sim.cores, Some(2));
        assert_eq!(sim.memory_gb, Some(4.0));
        assert!(sim.no_hw_encoders && sim.igpu);
        let hw = pc(true, 16, 32).simulate(&sim);
        assert_eq!(hw.cores, 2);
        assert!(hw.hw_h264.is_none() && !hw.hw_hevc && hw.integrated && hw.simulated);
        assert!(
            hw.summary().starts_with("Simulated hardware"),
            "{}",
            hw.summary()
        );
        assert_eq!(recommend(&hw), Profile::LowEnd);
        assert_eq!(Simulated::parse(""), None);
        // Only what is given changes.
        let hw = pc(true, 16, 32).simulate(&Simulated::parse("memory=6").unwrap());
        assert_eq!((hw.cores, hw.hw_hevc), (16, true));
    }

    #[test]
    fn simulated_encoder_speeds() {
        let sim = Simulated::parse("encoder-fps=270,engines=2").unwrap();
        let speeds = sim.speeds("h264_nvenc").unwrap();
        let balanced = speeds
            .iter()
            .find(|s| s.preset == Preset::Balanced)
            .unwrap();
        assert_eq!((balanced.single, balanced.pair), (270, 540));
        assert_eq!(
            Simulated::parse("cores=2").unwrap().speeds("h264_nvenc"),
            None
        );
    }

    #[test]
    fn codecs_belong_to_the_gpu_that_encodes_them() {
        let info = |name: &'static str| encode::EncoderInfo {
            name,
            label: encode::label(name).unwrap(),
            codec: encode::codec(name).unwrap(),
            hardware: encode::is_hardware(name),
        };
        // An RTX 3080 next to Intel graphics: only the Intel GPU encodes AV1.
        let nvenc = info("h264_nvenc");
        assert!(on_same_gpu(
            Some(&nvenc),
            &[info("hevc_nvenc"), info("hevc_qsv")]
        ));
        assert!(!on_same_gpu(
            Some(&nvenc),
            &[info("av1_qsv"), info("libsvtav1")]
        ));
        assert!(!on_same_gpu(None, &[info("av1_qsv")]));
    }

    fn source(name: &str, kind: &str, settings: serde_json::Value) -> SourceDef {
        SourceDef::new(name, kind, settings)
    }

    fn with_noise(name: &str, strength: f32) -> SourceDef {
        let mut s = source(name, "audio_input", serde_json::json!({}));
        s.audio.filters.push(estream_project::FilterDef {
            id: "ns".into(),
            kind: "noise_suppression".into(),
            enabled: true,
            settings: serde_json::json!({ "strength": strength, "amount": 100.0 }),
        });
        s
    }

    #[test]
    fn suggestions_list_only_heavy_features() {
        use estream_engine::audio_engine::filters::{NOISE_LIGHT, NOISE_STRONG};
        let sources = vec![
            with_noise("Mic", NOISE_STRONG),
            with_noise("Desk mic", NOISE_LIGHT),
            source("Alerts", "browser", serde_json::json!({ "fps": 60 })),
            source("Chat", "browser", serde_json::json!({ "fps": 30 })),
            source("Old", "browser", serde_json::json!({})),
        ];
        let list = suggestions(&sources);
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list[0].text(), "Strong noise suppression → Light (Mic)");
        assert_eq!(list[1].text(), "Browser sources at 30 fps (Alerts)");
        assert!(suggestions(&sources[1..2]).is_empty());
    }

    #[test]
    fn suggestions_change_only_what_they_name() {
        use estream_engine::Command;
        use estream_engine::audio_engine::filters::{NOISE_LIGHT, NOISE_STRONG};
        let sources = vec![
            with_noise("Mic", NOISE_STRONG),
            source(
                "Alerts",
                "browser",
                serde_json::json!({ "fps": 60, "url": "https://example.com" }),
            ),
        ];
        let list = suggestions(&sources);
        match list[0].commands(&sources).as_slice() {
            [Command::UpdateSourceAudio { source, audio }] => {
                assert_eq!(*source, sources[0].id);
                let s = &audio.filters[0].settings;
                assert_eq!(s["strength"].as_f64(), Some(NOISE_LIGHT as f64));
                assert_eq!(s["amount"].as_f64(), Some(100.0), "other settings kept");
            }
            other => panic!("{other:?}"),
        }
        match list[1].commands(&sources).as_slice() {
            [Command::SetSourceSettings { settings, .. }] => {
                assert_eq!(settings["fps"].as_i64(), Some(30));
                assert_eq!(settings["url"].as_str(), Some("https://example.com"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn profiles_round_trip() {
        let hw = pc(true, 16, 32);
        let now = covered(2);
        assert_eq!(now.profile(&hw), None);
        for p in Profile::ALL {
            let target = now.with_profile(p, &hw, &[Some(6000), None]);
            assert_eq!(target.profile(&hw), Some(p), "{p:?}");
        }
    }

    #[test]
    fn quality_records_hevc_only_with_a_hardware_encoder() {
        let now = covered(0);
        let with = now.with_profile(Profile::Quality, &pc(true, 16, 32), &[]);
        let without = now.with_profile(Profile::Quality, &pc(false, 16, 32), &[]);
        assert_eq!(with.rec_codec, VideoCodec::Hevc);
        assert_eq!(without.rec_codec, VideoCodec::H264);
    }

    #[test]
    fn gaming_is_lighter_than_balanced() {
        let hw = pc(true, 16, 32);
        let g = covered(1).with_profile(Profile::Gaming, &hw, &[]);
        let b = covered(1).with_profile(Profile::Balanced, &hw, &[]);
        assert_eq!(g.rec_preset, Preset::Performance);
        assert!(g.clip_buffer < b.clip_buffer);
        assert!(g.rec_quality > b.rec_quality);
        assert_eq!(Profile::Quality.lighter(), Some(Profile::Balanced));
    }

    #[test]
    fn bitrates_follow_the_platform_or_stay() {
        let hw = pc(true, 16, 32);
        let t = covered(2).with_profile(Profile::Balanced, &hw, &[Some(8000), None]);
        assert_eq!(t.streams[0].kbps, 8000);
        assert_eq!(t.streams[1].kbps, 6000);
    }

    #[test]
    fn changes_list_only_differences() {
        let hw = pc(true, 16, 32);
        let now = covered(1);
        let to = now.with_profile(Profile::Balanced, &hw, &[]);
        let lines = now.changes(&to, &["Twitch".into()], &[]);
        assert!(
            lines.contains(&"Recording quality: 22 → 20".to_owned()),
            "{lines:?}"
        );
        assert!(
            lines.iter().all(|l| !l.starts_with("Recording preset")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("Recording rate control"))
        );
        assert!(to.changes(&to, &[], &[]).is_empty());

        // Bitrate lines carry their reason, and only when the bitrate changes.
        let faster = now.with_profile(Profile::Balanced, &hw, &[Some(8_000)]);
        let lines = faster.changes(&to, &["Twitch".into()], &[Some("limited by your upload")]);
        assert!(
            lines.contains(
                &"Twitch bitrate: 8000 kbps → 6000 kbps (limited by your upload)".to_owned()
            ),
            "{lines:?}"
        );
        assert!(
            to.changes(&to, &["Twitch".into()], &[Some("platform maximum")])
                .is_empty()
        );
    }

    fn need(service: estream_media::Service, w: u32, h: u32, fps: f64) -> StreamNeed {
        StreamNeed {
            service,
            enabled: true,
            current_kbps: 6_000,
            audio_kbps: 160,
            width: w,
            height: h,
            fps,
        }
    }

    #[test]
    fn fast_upload_gets_the_platform_ceiling() {
        use estream_media::Service;
        let fits = budget(100_000.0, &[need(Service::YouTube, 1920, 1080, 60.0)]);
        let fit = fits[0].unwrap();
        assert_eq!(
            (fit.kbps, fit.limit, fit.short),
            (17_000, Limit::Platform, false)
        );
    }

    #[test]
    fn slow_upload_limits_and_warns() {
        use estream_media::Service;
        // 5 Mb/s: min(3750, 3500) - 160 audio.
        let fit = budget(5_000.0, &[need(Service::Twitch, 1920, 1080, 60.0)])[0].unwrap();
        assert_eq!((fit.kbps, fit.limit), (3_340, Limit::Upload));
        assert!(fit.short, "1080p60 needs about 4.5 Mb/s");
        // Very slow: the floor, still marked as short.
        let fit = budget(1_000.0, &[need(Service::Twitch, 1280, 720, 30.0)])[0].unwrap();
        assert_eq!(fit.kbps, FLOOR_KBPS);
        assert!(fit.short);
    }

    #[test]
    fn destinations_share_the_upload() {
        use estream_media::Service;
        let needs = [
            need(Service::Twitch, 1920, 1080, 60.0),
            need(Service::Kick, 1920, 1080, 60.0),
            StreamNeed {
                enabled: false,
                ..need(Service::YouTube, 1920, 1080, 60.0)
            },
        ];
        // 20 Mb/s: 15 Mb/s usable, 7.5 each, less 160 audio.
        let fits = budget(20_000.0, &needs);
        assert_eq!(fits[0].unwrap().kbps, 6_000, "Twitch's limit");
        assert_eq!(fits[0].unwrap().limit, Limit::Platform);
        assert_eq!(fits[1].unwrap().kbps, 7_340);
        assert_eq!(fits[1].unwrap().limit, Limit::Upload);
        assert_eq!(fits[2], None, "disabled destinations keep theirs");
    }

    #[test]
    fn congested_streams_get_what_got_through() {
        // 4 Mb/s got through: 3400 - 160 audio, rounded down.
        assert_eq!(fit_to_sent(4_000.0, 6_000, 160), Some(3_200));
        assert_eq!(fit_to_sent(0.0, 6_000, 160), Some(FLOOR_KBPS));
        assert_eq!(fit_to_sent(9_000.0, 6_000, 160), None, "never raised");
        assert_eq!(fit_to_sent(1_000.0, FLOOR_KBPS, 160), None);
    }

    #[test]
    fn custom_servers_are_only_lowered() {
        use estream_media::Service;
        let custom = need(Service::Custom, 1920, 1080, 60.0);
        let fit = budget(100_000.0, &[custom])[0].unwrap();
        assert_eq!((fit.kbps, fit.limit), (6_000, Limit::Kept));
        let fit = budget(6_000.0, &[custom])[0].unwrap();
        assert_eq!((fit.kbps, fit.limit), (4_340, Limit::Upload));
    }

    #[test]
    fn little_memory_keeps_the_buffer_short() {
        let t = covered(0).with_profile(Profile::Balanced, &pc(true, 8, 4), &[]);
        assert_eq!(t.clip_buffer, 60);
    }

    fn gpu(name: &str, vendor: u32, integrated: bool, display: bool) -> estream_gpu::GpuInfo {
        estream_gpu::GpuInfo {
            name: name.into(),
            vendor,
            device: 1,
            integrated,
            software: false,
            main_display: display,
            ..Default::default()
        }
    }

    #[test]
    fn only_hybrid_laptops_encode_on_the_integrated_gpu() {
        use estream_gpu::adapters::{INTEL, NVIDIA};
        let laptop = [
            gpu("NVIDIA GeForce GTX 1650 Ti", NVIDIA, false, false),
            gpu("Intel(R) UHD Graphics", INTEL, true, true),
        ];
        assert_eq!(hybrid_igpu(&laptop), Some(INTEL));
        // A desktop whose screen is on the discrete GPU, and an iGPU-only PC.
        let desktop = [
            gpu("Intel(R) UHD Graphics 770", INTEL, true, false),
            gpu("NVIDIA GeForce RTX 4070 Ti SUPER", NVIDIA, false, true),
        ];
        assert_eq!(hybrid_igpu(&desktop), None);
        assert_eq!(hybrid_igpu(&laptop[1..]), None);

        let hw = Hardware {
            igpu_h264: Some("h264_qsv"),
            igpu_hevc: Some("hevc_qsv"),
            ..pc(true, 8, 16)
        };
        let t = covered(1).with_profile(Profile::Gaming, &hw, &[]);
        assert_eq!(t.rec_encoder, "h264_qsv");
        assert_eq!(t.streams[0].encoder, "h264_qsv");
        let q = covered(1).with_profile(Profile::Quality, &hw, &[]);
        assert_eq!(q.rec_encoder, "hevc_qsv");
        let lines = covered(1).changes(&t, &["Twitch".into()], &[None]);
        assert!(
            lines
                .iter()
                .any(|l| l == "Recording encoder: NVIDIA NVENC H.264 → Intel QuickSync H.264"),
            "{lines:?}"
        );
        // Elsewhere the encoder stays Automatic.
        let t = covered(1).with_profile(Profile::Gaming, &pc(true, 8, 16), &[]);
        assert_eq!(t.rec_encoder, "auto");
    }
}
