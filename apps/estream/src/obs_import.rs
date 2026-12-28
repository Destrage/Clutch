//! Import from OBS: this PC's devices for matching, the new setup's name, and an OBS
//! profile's recording and stream settings applied to Clutch's settings.

use crate::settings::{DestinationConfig, Settings};
use estream_media::{Container, Service, StreamSettings, VideoCodec};
use estream_project::import::Report;
use estream_project::import::obs::{Codec, Device, Devices, ObsEncoder, ObsProfile};

/// The devices on this PC, for matching the ones an OBS collection names.
pub fn devices() -> Devices {
    use estream_engine::audio_engine::devices::{Direction, devices};
    let list = |d: Direction| {
        devices(d)
            .into_iter()
            .map(|d| Device {
                id: d.id,
                name: d.name,
            })
            .collect()
    };
    Devices {
        audio_inputs: list(Direction::Input),
        audio_outputs: list(Direction::Output),
        cameras: estream_capture::devices::cameras()
            .into_iter()
            .map(|c| Device {
                id: c.id,
                name: c.name,
            })
            .collect(),
        monitors: estream_capture::devices::displays().len(),
    }
}

/// A setup name for `name` that is a valid file name and not in `taken` ("Apex (2)").
pub fn setup_name(name: &str, taken: &[String]) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let mut base: String = clean
        .trim()
        .trim_end_matches('.')
        .chars()
        .take(50)
        .collect();
    let lower = base.to_lowercase();
    if base.is_empty() || lower.ends_with(".recovery") || lower.ends_with(".broken") {
        base = "From OBS".into();
    }
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if free(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base} ({i})"))
        .find(|n| free(n))
        .unwrap_or(base)
}

fn codec(c: Codec) -> VideoCodec {
    match c {
        Codec::H264 => VideoCodec::H264,
        Codec::Hevc => VideoCodec::Hevc,
        Codec::Av1 => VideoCodec::Av1,
    }
}

/// The Clutch encoder for an OBS one: the same hardware encoder when it opens here, else
/// "auto" (the best one that does), noted in `report`.
fn encoder(
    e: &ObsEncoder,
    available: &dyn Fn(VideoCodec) -> Vec<&'static str>,
    what: &str,
    report: &mut Report,
) -> (VideoCodec, String) {
    let c = codec(e.codec);
    let prefix = match e.codec {
        Codec::H264 => "h264",
        Codec::Hevc => "hevc",
        Codec::Av1 => "av1",
    };
    match e.family {
        Some(family) => {
            let name = format!("{prefix}_{family}");
            if available(c).contains(&name.as_str()) {
                return (c, name);
            }
            report.changed(
                what,
                format!(
                    "{} isn't available on this PC; Automatic picks the best encoder",
                    e.id
                ),
            );
        }
        None => report.changed(
            what,
            format!("{} became Automatic (the best encoder this PC has)", e.id),
        ),
    }
    (c, "auto".into())
}

fn service(name: &str) -> Service {
    let n = name.to_lowercase();
    if n.contains("twitch") {
        Service::Twitch
    } else if n.contains("youtube") {
        Service::YouTube
    } else if n.contains("facebook") {
        Service::Facebook
    } else if n.contains("kick") {
        Service::Kick
    } else if n.contains("rumble") {
        Service::Rumble
    } else if n.contains("tiktok") {
        Service::TikTok
    } else {
        Service::Custom
    }
}

/// Applies an OBS profile's recording and stream settings. The stream key is taken only
/// with `with_key`. What was set, changed or left out goes to `report`.
pub fn apply_profile(
    settings: &mut Settings,
    profile: &ObsProfile,
    with_key: bool,
    available: &dyn Fn(VideoCodec) -> Vec<&'static str>,
    report: &mut Report,
) {
    let r = &mut settings.recording;
    if let Some(folder) = &profile.recording_folder {
        if std::path::Path::new(folder).is_dir() {
            r.folder = folder.into();
        } else {
            report.changed(
                "Recording folder",
                format!("{folder} doesn't exist on this PC; your folder is kept"),
            );
        }
    }
    if let Some(format) = profile.recording_format.as_deref() {
        r.container = match format {
            "mkv" => Container::Mkv,
            "mp4" => Container::Mp4,
            "fragmented_mp4" => Container::FragmentedMp4,
            "mov" => Container::Mov,
            other => {
                report.changed(
                    "Recording format",
                    format!(
                        "{} recordings aren't available; recording as MKV",
                        other.to_uppercase()
                    ),
                );
                Container::Mkv
            }
        };
    }
    if let Some(e) = profile
        .recording_encoder
        .as_ref()
        .or(profile.stream_encoder.as_ref())
    {
        let (codec, name) = encoder(e, available, "Recording encoder", report);
        r.codec = codec;
        r.encoder = name;
    }
    report
        .imported
        .push(format!("Recording settings from “{}”", profile.name));

    let Some(stream) = &profile.stream else {
        return;
    };
    let service = service(&stream.service);
    let custom = service == Service::Custom;
    if custom && !stream.server.contains("://") {
        report.skipped("Stream service", "its server isn't a URL Clutch can use");
        return;
    }
    let server = if custom {
        stream.server.clone()
    } else {
        service.default_server().to_owned()
    };
    let taken = settings
        .destinations
        .iter()
        .any(|d| d.stream.service == service && (!custom || d.stream.server == server));
    if taken {
        report.changed(
            "Stream service",
            format!(
                "{} is already a destination; it's left as it is",
                service_name(service)
            ),
        );
        return;
    }
    let mut s = StreamSettings {
        service,
        server,
        ..Default::default()
    };
    if let Some(e) = &profile.stream_encoder {
        let (codec, name) = encoder(e, available, "Stream encoder", report);
        s.codec = codec;
        s.encoder = name;
    }
    if let Some(kbps) = profile.stream_kbps.filter(|k| *k > 0) {
        s.bitrate_kbps = kbps;
    }
    let mut dest = DestinationConfig {
        name: service_name(service).into(),
        stream: s,
        ..Default::default()
    };
    if with_key && !stream.key.is_empty() {
        dest.set_key(&stream.key);
    }
    settings.destinations.push(dest);
    report
        .imported
        .push(format!("Stream destination “{}”", service_name(service)));
    if dest_key_missing(settings) {
        report.changed(
            "Stream key",
            "not imported; Clutch asks for it the first time you go live",
        );
    }
}

fn service_name(s: Service) -> &'static str {
    match s {
        Service::Custom => "Custom server",
        other => other.label(),
    }
}

fn dest_key_missing(settings: &Settings) -> bool {
    settings
        .destinations
        .last()
        .is_some_and(|d| d.stream.key.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::import::obs::ObsStream;

    fn hw(c: VideoCodec) -> Vec<&'static str> {
        match c {
            VideoCodec::H264 => vec!["h264_nvenc", "libopenh264"],
            VideoCodec::Hevc => vec!["hevc_nvenc"],
            VideoCodec::Av1 => vec![],
        }
    }

    fn profile(key: &str) -> ObsProfile {
        ObsProfile {
            name: "Streaming".into(),
            recording_format: Some("fragmented_mp4".into()),
            recording_folder: Some("Z:/does/not/exist".into()),
            stream_encoder: ObsEncoder::from_id("obs_nvenc_h264_tex"),
            recording_encoder: ObsEncoder::from_id("obs_qsv11_av1"),
            stream_kbps: Some(7000),
            stream: Some(ObsStream {
                service: "Twitch".into(),
                server: "auto".into(),
                key: key.into(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn names_never_overwrite_a_setup() {
        let taken = vec!["Apex".to_owned(), "apex (2)".to_owned()];
        assert_eq!(setup_name("Apex", &taken), "Apex (3)");
        assert_eq!(setup_name("Valorant", &taken), "Valorant");
        assert_eq!(setup_name("A/B: C?", &[]), "A-B- C-");
        assert_eq!(setup_name("   ", &[]), "From OBS");
    }

    #[test]
    fn profile_without_the_key() {
        let mut s = Settings::default();
        let mut report = Report::default();
        apply_profile(&mut s, &profile("live_secret"), false, &hw, &mut report);
        assert_eq!(s.recording.container, Container::FragmentedMp4);
        // No QuickSync AV1 here: Automatic.
        assert_eq!(
            (s.recording.codec, s.recording.encoder.as_str()),
            (VideoCodec::Av1, "auto")
        );
        let d = s.destinations.last().unwrap();
        assert_eq!(d.stream.service, Service::Twitch);
        assert_eq!(d.stream.encoder, "h264_nvenc");
        assert_eq!(d.stream.bitrate_kbps, 7000);
        assert!(d.stream.key.is_empty() && d.key_protected.is_empty());
        assert!(report.changed.iter().any(|n| n.what == "Stream key"));
        assert!(report.changed.iter().any(|n| n.what == "Recording folder"));
    }

    #[test]
    fn profile_with_the_key_and_no_duplicate_destination() {
        let mut s = Settings::default();
        let mut report = Report::default();
        apply_profile(&mut s, &profile("live_secret"), true, &hw, &mut report);
        let count = s.destinations.len();
        assert_eq!(s.destinations.last().unwrap().stream.key, "live_secret");
        assert!(!report.changed.iter().any(|n| n.what == "Stream key"));
        // Importing again doesn't add Twitch twice.
        apply_profile(&mut s, &profile("live_secret"), true, &hw, &mut report);
        assert_eq!(s.destinations.len(), count);
    }
}
