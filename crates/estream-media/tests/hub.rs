//! Shared encoder sessions: outputs with the same video settings encode once.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{engine, probe, temp_dir, wait_frames};
use estream_media::hub::sessions_of;
use estream_media::{
    Container, Destination, MultiStream, RateControl, Recording, RecordingSettings, ReplayBuffer,
    StreamSettings,
};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

fn settings(dir: &Path) -> RecordingSettings {
    RecordingSettings {
        folder: dir.to_path_buf(),
        container: Container::Mkv,
        tracks: 0b11,
        source_tracks: false,
        replay_seconds: 20,
        ..Default::default()
    }
}

/// A recording started while the clip buffer runs joins its encoder, starts on a keyframe made
/// for it (not up to a keyframe interval late) and stays in sync; the buffer keeps every frame.
#[test]
fn recording_joins_the_clip_buffers_encoder() {
    let engine = engine();
    let dir = temp_dir("hub-share");
    std::thread::sleep(Duration::from_millis(300));
    let replay = ReplayBuffer::start(&engine, &settings(&dir)).unwrap();
    // Join mid-GOP (keyframes every 2 s).
    std::thread::sleep(Duration::from_millis(2900));
    let rec = Recording::start(&engine, &settings(&dir)).unwrap();
    assert_eq!(
        sessions_of(&engine),
        1,
        "the recording shares the buffer's encoder"
    );
    wait_frames(&rec, 10);
    std::thread::sleep(Duration::from_secs(3));
    let path = rec.stop(&engine).unwrap();
    assert_eq!(sessions_of(&engine), 1, "the buffer keeps its encoder");

    let p = probe(&path);
    eprintln!(
        "joined recording {:.2}s, streams {:?}",
        p.duration, p.stream_durations
    );
    assert!(
        p.duration > 2.7 && p.duration < 3.8,
        "recording {}",
        p.duration
    );
    assert_eq!(p.audio_streams(), 2);
    let v = p.stream_durations[0];
    for a in &p.stream_durations[1..] {
        assert!((v - a).abs() < 0.2, "A/V mismatch: video {v} audio {a}");
    }
    let (frames, _) = common::video_frames(&path);
    assert!(frames >= 75, "{frames} frames in a 3 s recording at 30 fps");

    std::thread::sleep(Duration::from_millis(500));
    let clip = replay.save().unwrap();
    replay.stop(&engine).unwrap();
    assert_eq!(sessions_of(&engine), 0);
    let p = probe(&clip);
    eprintln!("buffer {:.2}s", p.duration);
    assert!(
        p.duration > 6.0,
        "the buffer covers the whole run: {}",
        p.duration
    );
}

/// Different video settings get their own encoder.
#[test]
fn different_settings_encode_separately() {
    let engine = engine();
    let dir = temp_dir("hub-separate");
    std::thread::sleep(Duration::from_millis(300));
    let replay = ReplayBuffer::start(&engine, &settings(&dir)).unwrap();
    let rec = Recording::start(
        &engine,
        &RecordingSettings {
            quality: 30,
            ..settings(&dir)
        },
    )
    .unwrap();
    assert_eq!(sessions_of(&engine), 2);
    wait_frames(&rec, 10);
    rec.stop(&engine).unwrap();
    replay.stop(&engine).unwrap();
    assert_eq!(sessions_of(&engine), 0);
}

/// A stream destination that can't connect shares the recording's encoder without holding it
/// up: the recording keeps every frame.
#[test]
fn a_stalled_destination_never_holds_up_the_recording() {
    let engine = engine();
    let dir = temp_dir("hub-stalled");
    std::thread::sleep(Duration::from_millis(300));
    let stream_settings = StreamSettings {
        // Nothing listens here: the destination keeps reconnecting.
        server: "rtmp://127.0.0.1:9/live".into(),
        key: "test-key".into(),
        bitrate_kbps: 2_000,
        retry_delay_seconds: 1,
        ..Default::default()
    };
    // The recording with the stream's encoder settings shares its session.
    let rec_settings = RecordingSettings {
        rate_control: RateControl::Cbr,
        folder: dir.clone(),
        container: Container::Mkv,
        tracks: 0b1,
        source_tracks: false,
        ..stream_settings.encoder_settings()
    };
    let stream = MultiStream::start(
        &engine,
        &[Destination {
            name: "Nowhere".into(),
            settings: stream_settings,
        }],
    );
    let rec = Recording::start(&engine, &rec_settings).unwrap();
    if stream.is_ok() {
        assert_eq!(sessions_of(&engine), 1);
    }
    wait_frames(&rec, 10);
    std::thread::sleep(Duration::from_secs(3));
    let frames = rec.stats().unwrap().frames.load(Relaxed);
    let path = rec.stop(&engine).unwrap();
    if let Ok(stream) = stream {
        stream.stop(&engine).unwrap();
    }
    let p = probe(&path);
    eprintln!("{frames} frames, {:.2}s", p.duration);
    assert!(p.duration > 2.8, "recording {}", p.duration);
    assert!(frames >= 85, "{frames} frames");
}
