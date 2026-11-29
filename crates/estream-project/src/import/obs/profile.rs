//! OBS profiles: `basic.ini` (video, output), `service.json` (where to stream) and
//! `streamEncoder.json` (the stream encoder's settings).

use estream_core::Rational;
use std::path::Path;

/// What Clutch takes over from an OBS profile.
#[derive(Clone, Default, PartialEq)]
pub struct ObsProfile {
    pub name: String,
    /// Canvas width, height and frame rate (OBS's base resolution).
    pub canvas: Option<(u32, u32, Rational)>,
    /// OBS scales its output here; Clutch outputs the canvas size.
    pub output_size: Option<(u32, u32)>,
    pub recording_folder: Option<String>,
    /// "mp4", "fragmented_mp4", "mkv", "mov", "flv", "ts" or "m3u8".
    pub recording_format: Option<String>,
    pub stream_encoder: Option<ObsEncoder>,
    /// `None`: records with the stream's encoder.
    pub recording_encoder: Option<ObsEncoder>,
    pub stream_kbps: Option<u32>,
    pub stream: Option<ObsStream>,
}

impl std::fmt::Debug for ObsProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObsProfile")
            .field("name", &self.name)
            .field("canvas", &self.canvas)
            .field("recording_format", &self.recording_format)
            .field("stream_encoder", &self.stream_encoder)
            .field("stream_kbps", &self.stream_kbps)
            .field("stream", &self.stream)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

/// An OBS encoder, by codec and hardware family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObsEncoder {
    /// OBS's encoder id, e.g. "obs_nvenc_h264_tex".
    pub id: String,
    pub codec: Codec,
    /// "nvenc", "qsv" or "amf"; `None` for software encoders.
    pub family: Option<&'static str>,
}

impl ObsEncoder {
    /// From an OBS encoder id (advanced output) or simple-output name ("x264", "nvenc", …).
    pub fn from_id(id: &str) -> Option<Self> {
        let l = id.to_lowercase();
        if l.is_empty() || l == "none" {
            return None;
        }
        let codec = if l.contains("hevc") || l.contains("h265") {
            Codec::Hevc
        } else if l.contains("av1") {
            Codec::Av1
        } else {
            Codec::H264
        };
        let family = if l.contains("nvenc") {
            Some("nvenc")
        } else if l.contains("qsv") {
            Some("qsv")
        } else if l.contains("amf") || l.contains("amd") {
            Some("amf")
        } else {
            None
        };
        Some(Self {
            id: id.to_owned(),
            codec,
            family,
        })
    }
}

/// Where the profile streams to. The key is kept in memory only, and used only when the user
/// asks for it.
#[derive(Clone, PartialEq, Eq)]
pub struct ObsStream {
    /// The service's name as OBS lists it ("Twitch", "YouTube - RTMPS"), or "" for a custom
    /// server.
    pub service: String,
    /// "auto" or a server URL.
    pub server: String,
    pub key: String,
}

impl std::fmt::Debug for ObsStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObsStream")
            .field("service", &self.service)
            .field("server", &self.server)
            .field("key", &if self.key.is_empty() { "" } else { "<hidden>" })
            .finish()
    }
}

/// Reads the profile in `dir` (the folder holding `basic.ini`).
pub fn read_profile(dir: &Path) -> Result<ObsProfile, super::super::ImportError> {
    let path = dir.join("basic.ini");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| super::super::ImportError::Read(path.display().to_string(), e))?;
    let ini = Ini::parse(&text);
    let mut p = parse_ini(&ini);
    if p.name.is_empty() {
        p.name = super::stem(dir);
    }
    let json = |file: &str| {
        std::fs::read_to_string(dir.join(file))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    };
    p.stream = json("service.json").and_then(|v| stream(&v));
    if ini.get("Output", "Mode") == Some("Advanced")
        && let Some(kbps) = json("streamEncoder.json")
            .and_then(|v| v.get("bitrate").and_then(serde_json::Value::as_u64))
    {
        p.stream_kbps = u32::try_from(kbps).ok();
    }
    Ok(p)
}

/// The profile's `basic.ini` settings (everything but the JSON files).
pub(crate) fn parse_ini(ini: &Ini) -> ObsProfile {
    let num = |s: &str, k: &str| ini.get(s, k).and_then(|v| v.trim().parse::<u32>().ok());
    let canvas = match (num("Video", "BaseCX"), num("Video", "BaseCY")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h, fps(ini))),
        _ => None,
    };
    let output_size = match (num("Video", "OutputCX"), num("Video", "OutputCY")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
        _ => None,
    };
    let advanced = ini.get("Output", "Mode") == Some("Advanced");
    let (folder, format, stream_encoder, recording_encoder, kbps) = if advanced {
        let stream_encoder = ini.get("AdvOut", "Encoder").and_then(ObsEncoder::from_id);
        // "none": recording uses the stream's encoder.
        let rec = ini
            .get("AdvOut", "RecEncoder")
            .and_then(ObsEncoder::from_id);
        let ffmpeg = ini.get("AdvOut", "RecType") == Some("FFmpeg");
        let folder = if ffmpeg {
            ini.get("AdvOut", "FFFilePath")
        } else {
            ini.get("AdvOut", "RecFilePath")
        };
        (
            folder,
            ini.get("AdvOut", "RecFormat2")
                .or(ini.get("AdvOut", "RecFormat")),
            stream_encoder,
            rec,
            None,
        )
    } else {
        let stream_encoder = ini
            .get("SimpleOutput", "StreamEncoder")
            .and_then(ObsEncoder::from_id);
        // "Stream" quality records with the stream's encoder.
        let rec = match ini.get("SimpleOutput", "RecQuality") {
            Some("Stream") | None => None,
            Some(_) => ini
                .get("SimpleOutput", "RecEncoder")
                .and_then(ObsEncoder::from_id),
        };
        (
            ini.get("SimpleOutput", "FilePath"),
            ini.get("SimpleOutput", "RecFormat2")
                .or(ini.get("SimpleOutput", "RecFormat")),
            stream_encoder,
            rec,
            num("SimpleOutput", "VBitrate"),
        )
    };
    ObsProfile {
        name: ini.get("General", "Name").unwrap_or_default().to_owned(),
        canvas,
        output_size,
        recording_folder: folder.filter(|f| !f.is_empty()).map(str::to_owned),
        recording_format: format.and_then(container),
        stream_encoder,
        recording_encoder,
        stream_kbps: kbps,
        stream: None,
    }
}

/// OBS's frame rate setting: a common value ("59.94"), a whole number or a fraction.
fn fps(ini: &Ini) -> Rational {
    let int = |k: &str| {
        ini.get("Video", k)
            .and_then(|v| v.trim().parse::<u32>().ok())
    };
    match ini.get("Video", "FPSType").unwrap_or("0") {
        "1" => int("FPSInt").filter(|f| *f > 0).map(Rational::fps),
        "2" => match (int("FPSNum"), int("FPSDen")) {
            (Some(n), Some(d)) if n > 0 && d > 0 => Some(Rational::new(n, d)),
            _ => None,
        },
        _ => ini.get("Video", "FPSCommon").and_then(|c| match c.trim() {
            "59.94" => Some(Rational::new(60_000, 1001)),
            "29.97" => Some(Rational::new(30_000, 1001)),
            "23.976" => Some(Rational::new(24_000, 1001)),
            other => other
                .parse::<u32>()
                .ok()
                .filter(|f| *f > 0)
                .map(Rational::fps),
        }),
    }
    .unwrap_or(Rational::fps(30))
}

/// The container of an OBS recording format.
fn container(format: &str) -> Option<String> {
    let f = format.to_lowercase();
    Some(
        match f.as_str() {
            "mp4" => "mp4",
            // Crash-safe MP4.
            "hybrid_mp4" | "fragmented_mp4" => "fragmented_mp4",
            "mov" | "hybrid_mov" | "fragmented_mov" => "mov",
            "mkv" => "mkv",
            "flv" => "flv",
            "ts" | "mpegts" => "ts",
            "m3u8" => "m3u8",
            _ => return None,
        }
        .to_owned(),
    )
}

fn stream(v: &serde_json::Value) -> Option<ObsStream> {
    let kind = v.get("type")?.as_str()?;
    let s = v.get("settings")?;
    let text = |k: &str| {
        s.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    // WHIP keeps its token as "bearer_token".
    let key = match kind {
        "whip_custom" => text("bearer_token"),
        _ => text("key"),
    };
    Some(ObsStream {
        service: match kind {
            "rtmp_common" => text("service"),
            _ => String::new(),
        },
        server: text("server"),
        key,
    })
}

/// A minimal INI reader for OBS's config files: `[Section]`, `key=value`, `\\` escapes.
#[derive(Debug, Default)]
pub(crate) struct Ini {
    entries: Vec<(String, String, String)>,
}

impl Ini {
    pub(crate) fn parse(text: &str) -> Self {
        let mut section = String::new();
        let mut entries = Vec::new();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.to_owned();
            } else if let Some((k, v)) = line.split_once('=') {
                entries.push((section.clone(), k.trim().to_owned(), unescape(v.trim())));
            }
        }
        Self { entries }
    }

    pub(crate) fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|(s, k, _)| s == section && k == key)
            .map(|(_, _, v)| v.as_str())
    }
}

fn unescape(v: &str) -> String {
    v.replace("\\\\", "\\")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SIMPLE: &str = "\u{feff}[General]\nName=Untitled\n\n[SimpleOutput]\n\
        StreamEncoder=nvenc\nFilePath=C:\\\\Users\\\\me\\\\Videos\nRecFormat2=hybrid_mp4\n\
        VBitrate=6000\nRecQuality=Stream\nRecEncoder=nvenc\n\n[Output]\nMode=Simple\n\n\
        [Video]\nBaseCX=2560\nBaseCY=1440\nOutputCX=1280\nOutputCY=720\nFPSType=0\n\
        FPSCommon=59.94\n";

    #[test]
    fn simple_output_profile() {
        let p = parse_ini(&Ini::parse(SIMPLE));
        assert_eq!(p.name, "Untitled");
        assert_eq!(p.canvas, Some((2560, 1440, Rational::new(60_000, 1001))));
        assert_eq!(p.output_size, Some((1280, 720)));
        assert_eq!(p.recording_folder.as_deref(), Some("C:\\Users\\me\\Videos"));
        assert_eq!(p.recording_format.as_deref(), Some("fragmented_mp4"));
        let e = p.stream_encoder.unwrap();
        assert_eq!((e.codec, e.family), (Codec::H264, Some("nvenc")));
        assert_eq!(p.recording_encoder, None);
        assert_eq!(p.stream_kbps, Some(6000));
    }

    #[test]
    fn advanced_output_profile() {
        let text = "[Output]\nMode=Advanced\n[AdvOut]\nEncoder=obs_nvenc_hevc_tex\n\
            RecEncoder=obs_x264\nRecType=Standard\nRecFilePath=/home/me/Videos\nRecFormat2=mkv\n\
            [Video]\nBaseCX=1920\nBaseCY=1080\nFPSType=2\nFPSNum=50\nFPSDen=1\n";
        let p = parse_ini(&Ini::parse(text));
        assert_eq!(p.canvas, Some((1920, 1080, Rational::new(50, 1))));
        assert_eq!(p.recording_folder.as_deref(), Some("/home/me/Videos"));
        assert_eq!(p.recording_format.as_deref(), Some("mkv"));
        let s = p.stream_encoder.unwrap();
        assert_eq!((s.codec, s.family), (Codec::Hevc, Some("nvenc")));
        let r = p.recording_encoder.unwrap();
        assert_eq!((r.codec, r.family), (Codec::H264, None));
    }

    #[test]
    fn encoder_ids() {
        let f = |id: &str| ObsEncoder::from_id(id).map(|e| (e.codec, e.family));
        assert_eq!(f("jim_av1_nvenc"), Some((Codec::Av1, Some("nvenc"))));
        assert_eq!(f("obs_qsv11_v2"), Some((Codec::H264, Some("qsv"))));
        assert_eq!(f("h265_texture_amf"), Some((Codec::Hevc, Some("amf"))));
        assert_eq!(f("amd"), Some((Codec::H264, Some("amf"))));
        assert_eq!(f("x264"), Some((Codec::H264, None)));
        assert_eq!(f("none"), None);
    }

    #[test]
    fn stream_service_keeps_the_key_out_of_logs() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"type": "rtmp_common", "settings": {"service": "Twitch", "server": "auto", "key": "live_123"}}"#,
        )
        .unwrap();
        let s = stream(&v).unwrap();
        assert_eq!((s.service.as_str(), s.server.as_str()), ("Twitch", "auto"));
        assert_eq!(s.key, "live_123");
        assert!(!format!("{s:?}").contains("live_123"));
        let custom: serde_json::Value = serde_json::from_str(
            r#"{"type": "rtmp_custom", "settings": {"server": "rtmp://example.com/live", "key": "k"}}"#,
        )
        .unwrap();
        assert_eq!(stream(&custom).unwrap().service, "");
    }
}
