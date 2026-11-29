//! Importing an OBS scene collection (a fixture in OBS 30's format).

#![allow(clippy::unwrap_used)]

use estream_core::{BlendMode, BoundsMode, Crop, Rational, Rgba8};
use estream_project::import::obs::{Device, Devices, import_collection};
use estream_project::{ItemContent, Monitoring, Project, SceneItem, SourceDef, TransitionKind};
use glam::Vec2;

const APEX: &str = include_str!("fixtures/obs/apex.json");

fn devices() -> Devices {
    Devices {
        audio_inputs: vec![Device {
            id: "wasapi:{0.0.1.00000000}.{6b3e7c1a-1111-2222-3333-444455556666}".into(),
            name: "Microphone (Yeti)".into(),
        }],
        audio_outputs: vec![],
        cameras: vec![Device {
            id: "cam-1".into(),
            name: "Logitech BRIO".into(),
        }],
        monitors: 1,
    }
}

fn import() -> (Project, estream_project::import::Report) {
    import_collection(APEX, (1920, 1080, Rational::fps(60)), &devices()).unwrap()
}

fn source<'a>(p: &'a Project, name: &str) -> &'a SourceDef {
    p.sources.iter().find(|s| s.name == name).unwrap()
}

fn item<'a>(p: &'a Project, scene: &str, source_name: &str) -> &'a SceneItem {
    let scene = p.scenes.iter().find(|s| s.name == scene).unwrap();
    let id = source(p, source_name).id;
    let mut found = None;
    scene.walk(&mut |i| {
        if i.source_id() == Some(id) {
            found = Some(i);
        }
    });
    found.unwrap()
}

fn group<'a>(p: &'a Project, scene: &str, name: &str) -> &'a SceneItem {
    let scene = p.scenes.iter().find(|s| s.name == scene).unwrap();
    scene
        .items
        .iter()
        .find(|i| i.is_group() && i.name.as_deref() == Some(name))
        .unwrap()
}

#[test]
fn scenes_keep_their_order_and_the_program_scene() {
    let (p, report) = import();
    let names: Vec<&str> = p.scenes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Gaming", "BRB"]);
    assert_eq!(p.canvases.len(), 1);
    let canvas = &p.canvases[0];
    assert_eq!((canvas.width, canvas.height), (1920, 1080));
    assert_eq!(canvas.active_scene, Some(p.scenes[0].id));
    assert!(
        report.imported.contains(&"2 scenes".to_owned()),
        "{report:?}"
    );
    // Round-trips through the setup file format.
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), p);
}

#[test]
fn items_keep_their_place_and_size() {
    let (p, report) = import();
    let game = item(&p, "Gaming", "Game");
    assert_eq!(game.transform.bounds_mode, BoundsMode::Fit);
    assert_eq!(game.transform.bounds, Vec2::new(1920.0, 1080.0));
    assert!(game.locked);

    // Centered in OBS (align 0) at (960, 150) with a 600 × 300 page.
    let alerts = item(&p, "Gaming", "Alerts");
    assert_eq!(alerts.transform.position, Vec2::new(660.0, 0.0));
    assert_eq!(alerts.blend, BlendMode::Normal);
    assert!(report.changed.iter().any(|n| n.what == "Alerts"));

    let title = item(&p, "Gaming", "Title");
    assert!(!title.visible);
    assert!(
        report
            .skipped
            .iter()
            .any(|n| n.what == "Title: show/hide transition")
    );

    // The group keeps its children in its own space.
    let cams = group(&p, "Gaming", "Cam group");
    assert_eq!(cams.transform.position, Vec2::new(1500.0, 760.0));
    let ItemContent::Group { items } = &cams.content else {
        panic!("not a group")
    };
    assert_eq!(items[0].transform.scale, Vec2::splat(0.3125));
    assert_eq!(
        items[0].crop,
        Crop {
            left: 10,
            top: 0,
            right: 10,
            bottom: 0
        }
    );
}

#[test]
fn a_scene_inside_a_scene_becomes_a_group() {
    let (p, report) = import();
    let brb = group(&p, "Gaming", "BRB");
    assert!(!brb.visible);
    // A 960 × 540 stretched box of a 1920 × 1080 scene: half size.
    assert_eq!(brb.transform.scale, Vec2::splat(0.5));
    assert_eq!(brb.transform.position, Vec2::new(100.0, 100.0));
    assert_eq!(brb.transform.bounds_mode, BoundsMode::None);
    // The same source as the BRB scene's own item.
    let ItemContent::Group { items } = &brb.content else {
        panic!("not a group")
    };
    assert_eq!(items[0].source_id(), Some(source(&p, "Backdrop").id));
    assert!(report.changed.iter().any(|n| n.what == "BRB"));
}

#[test]
fn sources_map_to_clutch_sources() {
    let (p, report) = import();
    let game = source(&p, "Game");
    assert_eq!(game.kind, "game_capture");
    assert_eq!(game.settings["mode"], "window");
    assert_eq!(
        game.settings["window"],
        "r5apex_dx12.exe\u{1f}Respawn001\u{1f}Apex Legends"
    );
    assert_eq!(game.settings["cursor"], false);

    // Matched by name.
    let cam = source(&p, "Webcam");
    assert_eq!(
        (cam.kind.as_str(), cam.settings["device"].as_str()),
        ("camera", Some("cam-1"))
    );

    let alerts = source(&p, "Alerts");
    assert_eq!(alerts.kind, "browser");
    assert_eq!(alerts.settings["url"], "https://example.com/alerts");
    assert_eq!(
        (
            alerts.settings["width"].as_i64(),
            alerts.settings["height"].as_i64()
        ),
        (Some(600), Some(300))
    );
    assert_eq!(alerts.audio.monitoring, Monitoring::MonitorAndOutput);

    let title = source(&p, "Title");
    assert_eq!(title.kind, "text");
    assert_eq!(title.settings["font"], "Arial");
    let red: Rgba8 = serde_json::from_value(title.settings["color"].clone()).unwrap();
    assert_eq!(red, Rgba8::new(255, 0, 0, 128));
    assert_eq!(title.settings["align"], "center");

    let backdrop = source(&p, "Backdrop");
    assert_eq!(backdrop.kind, "color");
    let c: Rgba8 = serde_json::from_value(backdrop.settings["color"].clone()).unwrap();
    assert_eq!(c, Rgba8::new(255, 0, 0, 255));
    assert_eq!(backdrop.settings["width"], 400);

    let slides = source(&p, "Slides");
    assert_eq!(slides.kind, "media");
    assert_eq!(slides.settings["file"], "Z:/a.png");
    assert_eq!(slides.settings["playlist"], "Z:/b.png");
    assert_eq!(slides.settings["image_seconds"], 4.0);

    assert!(
        report
            .changed
            .iter()
            .any(|n| n.what == "Frame" && n.reason.starts_with("file not found"))
    );
}

#[test]
fn plugin_sources_become_placeholders_without_their_settings() {
    let (p, report) = import();
    let spectrum = source(&p, "Spectrum");
    assert_eq!(spectrum.kind, "obs:spectralizer");
    assert_eq!(spectrum.settings, serde_json::json!({}));
    // Still in its place in the scene.
    assert_eq!(
        item(&p, "Gaming", "Spectrum").transform.position,
        Vec2::new(0.0, 980.0)
    );
    assert!(
        report
            .skipped
            .iter()
            .any(|n| n.what == "Spectrum" && n.reason == "plugin source not available")
    );
    assert!(!serde_json::to_string(&p).unwrap().contains("do-not-copy"));
}

#[test]
fn audio_devices_settings_and_filters() {
    let (p, report) = import();
    let desktop = source(&p, "Desktop Audio");
    assert!(desktop.audio.global);
    assert_eq!(desktop.kind, "audio_output");
    assert_eq!(desktop.settings["device"], "");
    assert!((desktop.audio.volume_db + 6.02).abs() < 0.01);

    let mic = source(&p, "Mic/Aux");
    assert!(mic.audio.global && mic.audio.mono);
    assert_eq!(
        mic.settings["device"],
        "wasapi:{0.0.1.00000000}.{6b3e7c1a-1111-2222-3333-444455556666}"
    );
    assert_eq!(mic.audio.sync_offset_ms, 120);
    assert_eq!(mic.audio.tracks, 1);
    let kinds: Vec<&str> = mic.audio.filters.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(kinds, ["noise_suppression", "noise_gate"]);
    assert!(report.skipped.iter().any(|n| n.what.contains("VST")));

    let cam = source(&p, "Webcam");
    let kinds: Vec<(&str, bool)> = cam
        .filters
        .iter()
        .map(|f| (f.kind.as_str(), f.enabled))
        .collect();
    assert_eq!(kinds, [("chroma_key", true), ("color_correction", false)]);
    assert_eq!(cam.filters[0].settings["similarity"], 0.42);
    assert!(
        report
            .skipped
            .iter()
            .any(|n| n.what == "Webcam: filter \"Blur\"")
    );
}

#[test]
fn transition_and_hotkeys() {
    let (p, report) = import();
    assert_eq!(
        p.transition.kind,
        TransitionKind::Stinger {
            file: "Z:/stinger.webm".into(),
            point_ms: 600
        }
    );
    assert!(
        report
            .skipped
            .iter()
            .any(|n| n.what == "Transition \"Luma\"")
    );
    assert!(report.skipped.iter().any(|n| n.what == "Hotkeys"));
}

#[test]
fn unmatched_devices_are_kept_and_reported() {
    let (p, report) =
        import_collection(APEX, (1920, 1080, Rational::fps(60)), &Devices::default()).unwrap();
    let cam = source(&p, "Webcam");
    assert!(
        cam.settings["device"]
            .as_str()
            .unwrap()
            .contains("vid_046d")
    );
    assert!(
        report
            .changed
            .iter()
            .any(|n| n.what == "Webcam" && n.reason.contains("Logitech BRIO"))
    );
    assert_eq!(source(&p, "Mic/Aux").settings["device"], "");
    assert!(report.changed.iter().any(|n| n.what == "Mic/Aux"));
}

#[test]
fn not_a_collection() {
    assert!(import_collection("[]", (1920, 1080, Rational::fps(30)), &Devices::default()).is_err());
    assert!(import_collection("{", (1920, 1080, Rational::fps(30)), &Devices::default()).is_err());
}

/// Imports every OBS collection and profile on this machine (run by hand: `--ignored`).
#[test]
#[ignore = "reads this PC's OBS config"]
fn imports_the_collections_on_this_pc() {
    let Some(data) = estream_project::import::obs::find() else {
        eprintln!("no OBS config here");
        return;
    };
    for (name, path) in &data.collections {
        let json = std::fs::read_to_string(path).unwrap();
        let (p, report) =
            import_collection(&json, (1920, 1080, Rational::fps(60)), &Devices::default()).unwrap();
        eprintln!(
            "{name}: {} scenes, {} sources; {report:#?}",
            p.scenes.len(),
            p.sources.len()
        );
    }
    for (name, dir) in &data.profiles {
        let profile = estream_project::import::obs::read_profile(dir).unwrap();
        eprintln!("profile {name}: {profile:?}");
    }
}
