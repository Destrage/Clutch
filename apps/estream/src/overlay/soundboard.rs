//! Soundboard effects: the layer that shows soundboard pads' pictures and videos over every
//! scene of a canvas. One source per canvas (sized to it), on top of each of its scenes; the
//! page (`soundboard.html`) gets an `effect` message when a pad plays and `stop` when it stops.

use super::OverlayServer;
use estream_core::{CanvasId, PadId};
use estream_engine::{PropertySchema, SourceType};
use estream_project::{Pad, PadAnimation, PadVisual};
use serde_json::{Value, json};
use std::path::Path;

pub const KIND: &str = "soundboard_effects";

/// The setting naming the canvas a layer belongs to.
pub const CANVAS: &str = "canvas";

fn page(settings: &Value) -> Value {
    let int = |k: &str, d: u64| settings.get(k).and_then(Value::as_u64).unwrap_or(d);
    let source = settings
        .get("_source_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    json!({
        "url": super::page_url("soundboard", source),
        "width": int("width", 1920),
        "height": int("height", 1080),
        "fps": 60,
        "css": "body { background-color: rgba(0, 0, 0, 0); margin: 0; overflow: hidden; }",
    })
}

/// The effects layer (added by the app to each canvas that shows pad visuals; not offered in
/// Add source). Videos play muted: pad sounds are mixed by the Soundboard source.
pub fn source_type() -> SourceType {
    estream_capture::media::browser::page_source_type(
        KIND,
        "Soundboard effects",
        "Soundboard pictures and videos over every scene",
        |_| PropertySchema::new(vec![]),
        page,
    )
    .without_audio()
}

/// The settings of the layer for a canvas of this size.
pub fn settings(canvas: CanvasId, width: u32, height: u32) -> Value {
    json!({ CANVAS: canvas.to_string(), "width": width, "height": height })
}

/// The canvas a layer's settings name.
pub fn canvas_of(settings: &Value) -> Option<String> {
    settings
        .get(CANVAS)
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// The page message that shows `pad`'s visual from `path` (its file, or a copy the page can
/// play).
pub fn effect_message(
    pad: &Pad,
    visual: &PadVisual,
    path: &Path,
    server: &OverlayServer,
) -> String {
    let video = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webm") || e.eq_ignore_ascii_case("mp4"));
    let (ax, ay) = visual.place.anchor();
    let animation = match visual.animation {
        PadAnimation::None => "none",
        PadAnimation::Fade => "fade",
        PadAnimation::Pop => "pop",
        PadAnimation::Slide => "slide",
    };
    json!({
        "type": "effect",
        "key": pad.id.to_string(),
        "url": server.asset_url(path),
        "video": video,
        "ax": ax,
        "ay": ay,
        "size": visual.size.clamp(0.02, 1.0),
        "seconds": visual.seconds.max(0.0),
        "animation": animation,
    })
    .to_string()
}

/// The page message that takes `pad`'s visuals off at once (every pad's with `None`).
pub fn stop_message(pad: Option<PadId>) -> String {
    json!({ "type": "stop", "key": pad.map(|p| p.to_string()) }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::Place;

    #[test]
    fn effect_messages_carry_the_place_and_kind_of_media() {
        let server = OverlayServer::start(0, "t").unwrap();
        let mut pad = Pad::new("Confetti");
        let mut visual = PadVisual::new("C:/fx/confetti.WEBM");
        visual.place = Place::TopRight;
        visual.animation = PadAnimation::Pop;
        pad.visual = Some(visual.clone());
        let msg: Value = serde_json::from_str(&effect_message(
            &pad,
            &visual,
            Path::new(&visual.file),
            &server,
        ))
        .unwrap();
        assert_eq!(msg["type"], "effect");
        assert_eq!(msg["video"], true);
        assert_eq!(
            (msg["ax"].as_f64(), msg["ay"].as_f64()),
            (Some(1.0), Some(0.0))
        );
        assert_eq!(msg["animation"], "pop");
        assert!(msg["url"].as_str().unwrap().starts_with("/asset/"));
        let stop: Value = serde_json::from_str(&stop_message(None)).unwrap();
        assert!(stop["key"].is_null());
    }

    #[test]
    fn layers_know_their_canvas() {
        let id = CanvasId::new();
        let s = settings(id, 1080, 1920);
        assert_eq!(canvas_of(&s), Some(id.to_string()));
        assert_eq!(page(&s)["height"], 1920);
    }
}
