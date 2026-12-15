//! An OBS scene collection as a Clutch project.

use super::filters::{self, abgr};
use crate::import::{ImportError, Report};
use crate::{
    AudioConfig, Canvas, Direction, Monitoring, Project, Scene, SceneItem, SourceDef, Transition,
    TransitionKind,
};
use estream_core::{Alignment, BlendMode, BoundsMode, Crop, ItemTransform, Rational, SourceId};
use glam::Vec2;
use serde_json::{Value, json};
use std::collections::HashMap;

/// A device on this PC, for matching the ones a collection names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// The devices on this PC that sources can use.
#[derive(Clone, Debug, Default)]
pub struct Devices {
    pub audio_inputs: Vec<Device>,
    pub audio_outputs: Vec<Device>,
    pub cameras: Vec<Device>,
    /// How many screens there are.
    pub monitors: usize,
}

/// The global audio devices of a collection (heard in every scene).
const GLOBAL_AUDIO: &[&str] = &[
    "DesktopAudioDevice1",
    "DesktopAudioDevice2",
    "AuxAudioDevice1",
    "AuxAudioDevice2",
    "AuxAudioDevice3",
    "AuxAudioDevice4",
];

/// OBS alignment flags.
const LEFT: i64 = 1;
const RIGHT: i64 = 2;
const TOP: i64 = 4;
const BOTTOM: i64 = 8;

/// Scenes inside scenes are expanded at most this deep.
const MAX_DEPTH: usize = 8;

/// Imports the collection in `json` onto a canvas of `canvas` (width, height, fps), matching
/// devices against `devices`. Returns the project (one canvas) and what changed on the way.
pub fn import_collection(
    json: &str,
    canvas: (u32, u32, Rational),
    devices: &Devices,
) -> Result<(Project, Report), ImportError> {
    let doc: Value =
        serde_json::from_str(json).map_err(|e| ImportError::NotACollection(e.to_string()))?;
    let Some(sources) = doc.get("sources").and_then(Value::as_array) else {
        return Err(ImportError::NotACollection("no sources".into()));
    };
    let groups = doc.get("groups").and_then(Value::as_array);
    let all: Vec<&Value> = sources.iter().chain(groups.into_iter().flatten()).collect();
    let mut im = Importer {
        devices,
        canvas: Vec2::new(canvas.0 as f32, canvas.1 as f32),
        by_uuid: HashMap::new(),
        by_name: HashMap::new(),
        made: HashMap::new(),
        sources: Vec::new(),
        placeholders: 0,
        nested: Vec::new(),
        report: Report::default(),
    };
    for s in &all {
        if let Some(u) = s.get("uuid").and_then(Value::as_str) {
            im.by_uuid.insert(u.to_owned(), s);
        }
        im.by_name.insert(text(s, "name").to_owned(), s);
    }

    let mut main = Canvas::new("Main", canvas.0, canvas.1, canvas.2);
    // Scenes in OBS's order, then any it left out.
    let mut order: Vec<&str> = doc
        .get("scene_order")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|o| o.get("name").and_then(Value::as_str))
        .collect();
    for s in sources {
        if text(s, "id") == "scene" && !order.contains(&text(s, "name")) {
            order.push(text(s, "name"));
        }
    }
    let mut scenes = Vec::new();
    for name in order {
        let Some(obs) = im
            .by_name
            .get(name)
            .copied()
            .filter(|s| text(s, "id") == "scene")
        else {
            continue;
        };
        let mut scene = Scene::new(name, main.id);
        im.nested.push(name.to_owned());
        scene.items = im.items(obs, 0);
        im.nested.pop();
        scenes.push(scene);
    }
    if scenes.is_empty() {
        scenes.push(Scene::new("Scene", main.id));
    }
    let current = doc
        .get("current_program_scene")
        .or(doc.get("current_scene"))
        .and_then(Value::as_str);
    main.active_scene = scenes
        .iter()
        .find(|s| Some(s.name.as_str()) == current)
        .or(scenes.first())
        .map(|s| s.id);

    for key in GLOBAL_AUDIO {
        if let Some(obs) = doc.get(*key).filter(|v| v.is_object()) {
            let id = im.source(obs);
            if let Some(def) = im.sources.iter_mut().find(|s| s.id == id) {
                def.audio.global = true;
            }
        }
    }
    let transition = im.transition(&doc);
    if has_hotkeys(&doc) {
        im.report.skipped(
            "Hotkeys",
            "set them again in Clutch (Settings or the command palette)",
        );
    }

    let mut report = im.report;
    let placeholders = im.placeholders;
    let real = im.sources.len() - placeholders;
    report.imported.push(count(scenes.len(), "scene"));
    report.imported.push(count(real, "source"));
    let filters: usize = im
        .sources
        .iter()
        .map(|s| s.filters.len() + s.audio.filters.len())
        .sum();
    if filters > 0 {
        report.imported.push(count(filters, "filter"));
    }
    let project = Project {
        canvases: vec![main],
        scenes,
        sources: im.sources,
        transition,
        ..Default::default()
    };
    Ok((project, report))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

fn int(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(Value::as_i64)
}

fn flag(v: &Value, k: &str, default: bool) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(default)
}

fn vec2(v: &Value, k: &str) -> Option<Vec2> {
    let p = v.get(k)?;
    Some(Vec2::new(num(p, "x")? as f32, num(p, "y")? as f32))
}

/// OBS's id without its version suffix ("text_gdiplus_v3" → "text_gdiplus").
fn base(id: &str) -> &str {
    match id.rsplit_once("_v") {
        Some((b, v)) if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) => b,
        _ => id,
    }
}

/// OBS's alignment flags as a fraction of the size (0, 0.5 or 1 per axis).
fn anchor(align: i64) -> Vec2 {
    let x = if align & LEFT != 0 {
        0.0
    } else if align & RIGHT != 0 {
        1.0
    } else {
        0.5
    };
    let y = if align & TOP != 0 {
        0.0
    } else if align & BOTTOM != 0 {
        1.0
    } else {
        0.5
    };
    Vec2::new(x, y)
}

fn alignment(align: i64) -> Alignment {
    use Alignment::*;
    match (align & (LEFT | RIGHT), align & (TOP | BOTTOM)) {
        (LEFT, TOP) => TopLeft,
        (0, TOP) => Top,
        (RIGHT, TOP) => TopRight,
        (LEFT, 0) => Left,
        (RIGHT, 0) => Right,
        (LEFT, BOTTOM) => BottomLeft,
        (0, BOTTOM) => Bottom,
        (RIGHT, BOTTOM) => BottomRight,
        _ => Center,
    }
}

/// An OBS window string ("Title:Class:exe", with ':' written as "#3A") as Clutch's window
/// key (exe, class and title).
fn window_key(obs: &str) -> String {
    let decode = |s: &str| s.replace("#3A", ":").replace("#22", "#");
    let mut parts = obs.splitn(3, ':');
    let title = decode(parts.next().unwrap_or_default());
    let class = decode(parts.next().unwrap_or_default());
    let exe = decode(parts.next().unwrap_or_default());
    if exe.is_empty() && class.is_empty() {
        return String::new();
    }
    format!("{exe}\u{1f}{class}\u{1f}{title}")
}

fn window_exe(obs: &str) -> String {
    obs.splitn(3, ':')
        .nth(2)
        .unwrap_or_default()
        .replace("#3A", ":")
        .replace("#22", "#")
}

fn color(c: estream_core::Rgba8) -> Value {
    serde_json::to_value(c).unwrap_or_default()
}

/// Finds `id`/`name` among `list`: the same id (or one ending in it), else the same name.
fn find_device<'d>(list: &'d [Device], id: &str, name: &str) -> Option<&'d Device> {
    let id = id.to_lowercase();
    list.iter()
        .find(|d| {
            let did = d.id.to_lowercase();
            !id.is_empty() && (did == id || did.ends_with(&id) || id.ends_with(&did))
        })
        .or_else(|| {
            list.iter()
                .find(|d| !name.is_empty() && d.name.eq_ignore_ascii_case(name))
        })
}

fn has_hotkeys(v: &Value) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, v)| {
            (k == "hotkeys"
                && v.as_object().is_some_and(|h| {
                    h.values()
                        .any(|b| b.as_array().is_some_and(|a| !a.is_empty()))
                }))
                || has_hotkeys(v)
        }),
        Value::Array(a) => a.iter().any(has_hotkeys),
        _ => false,
    }
}

struct Importer<'a> {
    devices: &'a Devices,
    canvas: Vec2,
    by_uuid: HashMap<String, &'a Value>,
    by_name: HashMap<String, &'a Value>,
    /// OBS source (uuid, else name) → the Clutch source made for it.
    made: HashMap<String, SourceId>,
    sources: Vec<SourceDef>,
    placeholders: usize,
    /// The scenes being expanded (a scene inside itself stops here).
    nested: Vec<String>,
    report: Report,
}

impl<'a> Importer<'a> {
    /// The OBS source an item shows.
    fn target(&self, item: &Value) -> Option<&'a Value> {
        item.get("source_uuid")
            .and_then(Value::as_str)
            .and_then(|u| self.by_uuid.get(u))
            .or_else(|| self.by_name.get(text(item, "name")))
            .copied()
    }

    /// The items of an OBS scene or group, bottom first.
    fn items(&mut self, obs: &'a Value, depth: usize) -> Vec<SceneItem> {
        let list = obs
            .get("settings")
            .and_then(|s| s.get("items"))
            .and_then(Value::as_array);
        list.into_iter()
            .flatten()
            .filter_map(|it| self.item(it, depth))
            .collect()
    }

    fn item(&mut self, it: &'a Value, depth: usize) -> Option<SceneItem> {
        let Some(target) = self.target(it) else {
            self.report
                .skipped(text(it, "name"), "the collection doesn't have this source");
            return None;
        };
        let name = text(target, "name").to_owned();
        let crop = Crop {
            left: int(it, "crop_left").unwrap_or(0).max(0) as u32,
            top: int(it, "crop_top").unwrap_or(0).max(0) as u32,
            right: int(it, "crop_right").unwrap_or(0).max(0) as u32,
            bottom: int(it, "crop_bottom").unwrap_or(0).max(0) as u32,
        };
        let mut item = match text(target, "id") {
            "group" => {
                let children = self.items(target, depth);
                let mut g = SceneItem::group(name.clone(), children);
                let s = target.get("settings").cloned().unwrap_or_default();
                let size = match (num(&s, "cx"), num(&s, "cy")) {
                    (Some(w), Some(h)) => Some(Vec2::new(w as f32, h as f32)),
                    _ => None,
                };
                g.transform = self.transform(it, size, Crop::NONE, &name);
                g
            }
            "scene" => {
                if depth >= MAX_DEPTH || self.nested.contains(&name) {
                    self.report
                        .skipped(&name, "a scene that shows itself can't be imported");
                    return None;
                }
                self.nested.push(name.clone());
                let children = self.items(target, depth + 1);
                self.nested.pop();
                self.report
                    .changed(&name, "a scene inside a scene became a group of its items");
                if crop != Crop::NONE {
                    self.report
                        .changed(&name, "the crop of a scene inside a scene isn't kept");
                }
                let mut g = SceneItem::group(name.clone(), children);
                g.transform = self.nested_transform(it);
                g
            }
            _ => {
                let id = self.source(target);
                let mut item = SceneItem::source(id);
                let native = self.native_size(target);
                item.transform = self.transform(it, native, crop, &name);
                item.crop = crop;
                item
            }
        };
        item.visible = flag(it, "visible", true);
        item.locked = flag(it, "locked", false);
        item.blend = match text(it, "blend_type") {
            "" | "normal" => BlendMode::Normal,
            "additive" => BlendMode::Additive,
            "multiply" => BlendMode::Multiply,
            "screen" => BlendMode::Screen,
            other => {
                self.report
                    .changed(&name, format!("blend mode \"{other}\" became normal"));
                BlendMode::Normal
            }
        };
        let animated = ["show_transition", "hide_transition"]
            .iter()
            .any(|k| it.get(*k).is_some_and(|t| !text(t, "id").is_empty()));
        if animated {
            self.report.skipped(
                format!("{name}: show/hide transition"),
                "use the item's show and hide animations instead",
            );
        }
        Some(item)
    }

    /// The size OBS lays an item out from, when the collection tells it.
    fn native_size(&self, obs: &Value) -> Option<Vec2> {
        let s = obs.get("settings")?;
        let size = |w: &str, h: &str, d: Vec2| {
            Vec2::new(
                num(s, w).map_or(d.x, |v| v as f32),
                num(s, h).map_or(d.y, |v| v as f32),
            )
        };
        match base(text(obs, "id")) {
            "color_source" => Some(size("width", "height", self.canvas)),
            "browser_source" => Some(size("width", "height", Vec2::new(800.0, 600.0))),
            _ => None,
        }
    }

    /// An OBS item transform in Clutch terms (`native`: the source's size, when known).
    fn transform(
        &mut self,
        it: &Value,
        native: Option<Vec2>,
        crop: Crop,
        what: &str,
    ) -> ItemTransform {
        let pos = vec2(it, "pos").unwrap_or(Vec2::ZERO);
        let scale = vec2(it, "scale").unwrap_or(Vec2::ONE);
        let rotation = num(it, "rot").unwrap_or(0.0) as f32;
        let align = int(it, "align").unwrap_or(LEFT | TOP);
        let bounds = vec2(it, "bounds").unwrap_or(Vec2::ZERO);
        let bounds_mode = match int(it, "bounds_type").unwrap_or(0) {
            0 => BoundsMode::None,
            1 => BoundsMode::Stretch,
            2 => BoundsMode::Fit,
            3 => BoundsMode::Fill,
            _ => {
                self.report
                    .changed(what, "its bounding box scales to fit (OBS's width/height-only modes aren't available)");
                BoundsMode::Fit
            }
        };
        // Clutch places the box's top-left corner; OBS places the point `align` names.
        let position = if align == LEFT | TOP {
            pos
        } else {
            let cropped = |n: Vec2| {
                (n - Vec2::new(
                    (crop.left + crop.right) as f32,
                    (crop.top + crop.bottom) as f32,
                ))
                .max(Vec2::ZERO)
                    * scale
            };
            let size = if bounds_mode != BoundsMode::None {
                Some(bounds)
            } else {
                native.map(cropped)
            };
            match size {
                Some(size) => {
                    pos - Vec2::from_angle(rotation.to_radians()).rotate(anchor(align) * size)
                }
                None => {
                    // Captures usually fill the canvas.
                    let guess = cropped(self.canvas);
                    self.report.changed(
                        what,
                        "it was placed by its center or another corner; check where it sits",
                    );
                    pos - Vec2::from_angle(rotation.to_radians()).rotate(anchor(align) * guess)
                }
            }
        };
        ItemTransform {
            position,
            rotation,
            scale,
            bounds_mode,
            bounds,
            bounds_alignment: alignment(int(it, "bounds_align").unwrap_or(0)),
        }
    }

    /// A scene inside a scene becomes a group, which has no bounding box: its bounds become
    /// a scale of the canvas-sized scene.
    fn nested_transform(&mut self, it: &Value) -> ItemTransform {
        let mut t = self.transform(it, Some(self.canvas), Crop::NONE, "");
        if t.bounds_mode != BoundsMode::None && self.canvas.x > 0.0 && self.canvas.y > 0.0 {
            let ratio = t.bounds / self.canvas;
            let scale = match t.bounds_mode {
                BoundsMode::Stretch => ratio,
                BoundsMode::Fill => Vec2::splat(ratio.x.max(ratio.y)),
                _ => Vec2::splat(ratio.x.min(ratio.y)),
            };
            // Where the scaled scene sits inside the box.
            let spare = t.bounds - self.canvas * scale;
            let inside = t.bounds_alignment.factors() * spare;
            t.position += Vec2::from_angle(t.rotation.to_radians()).rotate(inside);
            t.scale = scale;
            t.bounds_mode = BoundsMode::None;
        }
        t
    }

    /// The Clutch source for an OBS source (made once, shared by every item that shows it).
    fn source(&mut self, obs: &Value) -> SourceId {
        let key = obs
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or_else(|| text(obs, "name"))
            .to_owned();
        if let Some(id) = self.made.get(&key) {
            return *id;
        }
        let def = self.map_source(obs);
        let id = def.id;
        self.made.insert(key, id);
        self.sources.push(def);
        id
    }

    fn map_source(&mut self, obs: &Value) -> SourceDef {
        let name = text(obs, "name").to_owned();
        let obs_id = text(obs, "id");
        let s = obs.get("settings").cloned().unwrap_or(json!({}));
        let mut has_audio = true;
        let mapped = match base(obs_id) {
            "monitor_capture"
            | "xshm_input"
            | "display_capture"
            | "screen_capture"
            | "pipewire-desktop-capture-source"
            | "pipewire-screen-capture-source" => {
                has_audio = false;
                // macOS: 1 = a window.
                if base(obs_id) == "screen_capture" && int(&s, "type") == Some(1) {
                    self.report
                        .changed(&name, "choose the window again in its settings");
                    Some((
                        "window_capture",
                        json!({ "window": "", "cursor": flag(&s, "show_cursor", true) }),
                    ))
                } else {
                    if obs_id.starts_with("pipewire") {
                        self.report
                            .changed(&name, "choose the screen again when Clutch asks");
                    } else if self.devices.monitors > 1 {
                        self.report.changed(
                            &name,
                            "it shows your main screen; pick another screen in its settings if needed",
                        );
                    }
                    let cursor = flag(&s, "capture_cursor", flag(&s, "show_cursor", true));
                    Some((
                        "display_capture",
                        json!({ "monitor": "", "cursor": cursor }),
                    ))
                }
            }
            "window_capture" | "xcomposite_input" | "pipewire-window-capture-source" => {
                let key = if cfg!(windows) || base(obs_id) == "window_capture" {
                    window_key(text(&s, "window"))
                } else {
                    String::new()
                };
                if key.is_empty() {
                    self.report
                        .changed(&name, "choose the window again in its settings");
                }
                Some((
                    "window_capture",
                    json!({ "window": key, "cursor": flag(&s, "cursor", true) }),
                ))
            }
            "game_capture" => {
                let mode = match text(&s, "capture_mode") {
                    "window" => "window",
                    "hotkey" => {
                        self.report.changed(
                            &name,
                            "\"capture with hotkey\" became \"any fullscreen game\"",
                        );
                        "auto"
                    }
                    _ => "auto",
                };
                Some((
                    "game_capture",
                    json!({
                        "mode": mode,
                        "window": window_key(text(&s, "window")),
                        "cursor": flag(&s, "capture_cursor", true),
                        "audio": flag(&s, "capture_audio", false),
                    }),
                ))
            }
            "dshow_input" | "av_capture_input" | "macos-avcapture" | "v4l2_input" => {
                let (id, device_name) = match base(obs_id) {
                    "dshow_input" => {
                        let v = text(&s, "video_device_id");
                        let (n, path) = v.split_once(':').unwrap_or((v, ""));
                        (path.to_owned(), n.to_owned())
                    }
                    "v4l2_input" => (text(&s, "device_id").to_owned(), String::new()),
                    _ => (
                        text(&s, "device").to_owned(),
                        text(&s, "device_name").to_owned(),
                    ),
                };
                let device = match find_device(&self.devices.cameras, &id, &device_name) {
                    Some(d) => d.id.clone(),
                    None => {
                        let shown = if device_name.is_empty() {
                            &id
                        } else {
                            &device_name
                        };
                        self.report.changed(
                            &name,
                            format!("camera \"{shown}\" isn't connected; pick one in its settings"),
                        );
                        id
                    }
                };
                Some(("camera", json!({ "device": device })))
            }
            "wasapi_input_capture"
            | "pulse_input_capture"
            | "alsa_input_capture"
            | "coreaudio_input_capture" => {
                let device = self.audio_device(&s, true, &name);
                Some(("audio_input", json!({ "device": device })))
            }
            "wasapi_output_capture" | "pulse_output_capture" | "coreaudio_output_capture" => {
                let device = self.audio_device(&s, false, &name);
                Some(("audio_output", json!({ "device": device })))
            }
            "wasapi_process_output_capture" => {
                let exe = window_exe(text(&s, "window"));
                Some(("app_audio", json!({ "app": exe })))
            }
            "image_source" => {
                has_audio = false;
                let file = text(&s, "file").to_owned();
                self.check_file(&name, &file);
                Some(("image", json!({ "path": file })))
            }
            "color_source" => {
                has_audio = false;
                let size = self.native_size(obs).unwrap_or(self.canvas);
                let c = abgr(num(&s, "color").map_or(0xffff_ffff, |v| v as u64));
                Some((
                    "color",
                    json!({
                        "width": size.x.round() as i64,
                        "height": size.y.round() as i64,
                        "style": "solid",
                        "color": color(c),
                    }),
                ))
            }
            "text_gdiplus" | "text_ft2_source" => {
                has_audio = false;
                Some(("text", self.text(&s, base(obs_id) == "text_gdiplus", &name)))
            }
            "ffmpeg_source" => {
                if flag(&s, "is_local_file", true) {
                    let file = text(&s, "local_file").to_owned();
                    self.check_file(&name, &file);
                    Some((
                        "media",
                        json!({ "file": file, "loop": flag(&s, "looping", false) }),
                    ))
                } else {
                    self.report
                        .skipped(&name, "network streams can't be played as media yet");
                    None
                }
            }
            "vlc_source" | "slideshow" => {
                let files: Vec<String> = s
                    .get("playlist")
                    .or(s.get("files"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|f| !flag(f, "hidden", false))
                    .map(|f| text(f, "value").to_owned())
                    .filter(|f| !f.is_empty())
                    .collect();
                let slideshow = base(obs_id) == "slideshow";
                if slideshow {
                    has_audio = false;
                }
                let mut settings = json!({
                    "file": files.first().cloned().unwrap_or_default(),
                    "playlist": files.iter().skip(1).cloned().collect::<Vec<_>>().join("\n"),
                    "loop": flag(&s, "loop", true),
                    "shuffle": flag(&s, "shuffle", flag(&s, "randomize", false)),
                });
                if slideshow {
                    settings["image_seconds"] = json!(
                        (num(&s, "slide_time").unwrap_or(8000.0) / 1000.0).clamp(0.5, 3600.0)
                    );
                }
                Some(("media", settings))
            }
            "browser_source" => {
                let url = if flag(&s, "is_local_file", false) {
                    let file = text(&s, "local_file").replace('\\', "/");
                    self.check_file(&name, &file);
                    if file.starts_with('/') {
                        format!("file://{file}")
                    } else {
                        format!("file:///{file}")
                    }
                } else {
                    text(&s, "url").to_owned()
                };
                let size = self.native_size(obs).unwrap_or(Vec2::new(800.0, 600.0));
                let fps = if flag(&s, "fps_custom", false) {
                    num(&s, "fps").unwrap_or(30.0)
                } else {
                    30.0
                };
                let mut settings = json!({
                    "url": url,
                    "width": size.x.round() as i64,
                    "height": size.y.round() as i64,
                    "fps": fps.clamp(1.0, 60.0).round() as i64,
                });
                if let Some(css) = s.get("css").and_then(Value::as_str) {
                    settings["css"] = json!(css);
                }
                Some(("browser", settings))
            }
            "decklink-input" => {
                self.report
                    .skipped(&name, "Blackmagic capture cards aren't supported yet");
                None
            }
            "ndi_source" => {
                self.report.skipped(&name, "NDI isn't supported yet");
                None
            }
            _ => {
                self.report.skipped(&name, "plugin source not available");
                None
            }
        };
        let mut def = match mapped {
            Some((kind, settings)) => SourceDef::new(&name, kind, settings),
            None => {
                // Keeps the item's place in its scenes; it shows as unavailable.
                self.placeholders += 1;
                SourceDef::new(&name, format!("obs:{obs_id}"), json!({}))
            }
        };
        if has_audio {
            def.audio = self.audio(obs, &name);
        }
        for f in obs
            .get("filters")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if filters::is_audio(text(f, "id")) {
                if let Some(f) = filters::audio(f, &name, &mut self.report) {
                    def.audio.filters.push(f);
                }
            } else if let Some(f) = filters::video(f, &name, &mut self.report) {
                def.filters.push(f);
            }
        }
        def
    }

    fn check_file(&mut self, name: &str, file: &str) {
        if !file.is_empty() && !std::path::Path::new(file).exists() {
            self.report
                .changed(name, format!("file not found on this PC: {file}"));
        }
    }

    fn audio_device(&mut self, s: &Value, input: bool, name: &str) -> String {
        let id = text(s, "device_id");
        if id.is_empty() || id == "default" {
            return String::new();
        }
        let list = if input {
            &self.devices.audio_inputs
        } else {
            &self.devices.audio_outputs
        };
        match find_device(list, id, "") {
            Some(d) => d.id.clone(),
            None => {
                self.report.changed(
                    name,
                    "its audio device isn't connected; it uses the default device until you pick one",
                );
                String::new()
            }
        }
    }

    fn audio(&mut self, obs: &Value, name: &str) -> AudioConfig {
        let volume = num(obs, "volume").unwrap_or(1.0);
        let volume_db = if volume <= 0.0 {
            -96.0
        } else {
            (20.0 * volume.log10()).clamp(-96.0, 26.0) as f32
        };
        let sync_ns = int(obs, "sync").unwrap_or(0);
        if sync_ns < 0 {
            self.report.changed(
                name,
                "a negative sync offset isn't supported; delay the other sources instead",
            );
        }
        let mixers = int(obs, "mixers").unwrap_or(0x3f);
        AudioConfig {
            volume_db,
            muted: flag(obs, "muted", false),
            balance: num(obs, "balance").unwrap_or(0.5).clamp(0.0, 1.0) as f32,
            // OBS's "force mono" source flag.
            mono: int(obs, "flags").unwrap_or(0) & 2 != 0,
            sync_offset_ms: (sync_ns.max(0) / 1_000_000) as u32,
            monitoring: match int(obs, "monitoring_type").unwrap_or(0) {
                1 => Monitoring::MonitorOnly,
                2 => Monitoring::MonitorAndOutput,
                _ => Monitoring::Off,
            },
            tracks: (mixers & 0x3f) as u8,
            global: false,
            filters: Vec::new(),
            push_to_talk: None,
        }
    }

    /// OBS text settings (GDI+ on Windows, FreeType elsewhere) as Clutch text settings.
    fn text(&mut self, s: &Value, gdi: bool, name: &str) -> Value {
        let font = s.get("font").cloned().unwrap_or_default();
        let face = text(&font, "face");
        let size = num(&font, "size").unwrap_or(72.0);
        let mut out = json!({
            "text": text(s, "text"),
            "size": size,
        });
        if !face.is_empty() {
            out["font"] = json!(face);
        }
        if gdi {
            // GDI+ colors are 0xBBGGRR with a separate 0–100 opacity.
            let opacity = num(s, "opacity").unwrap_or(100.0).clamp(0.0, 100.0) / 100.0;
            let rgb = |k: &str, d: u64| {
                let mut c = abgr(num(s, k).map_or(d, |v| v as u64));
                c.a = (opacity * 255.0).round() as u8;
                c
            };
            out["color"] = color(rgb("color", 0xffffff));
            if flag(s, "gradient", false) {
                out["gradient"] = json!(true);
                out["gradient_color"] = color(rgb("gradient_color", 0xffffff));
            }
            if flag(s, "outline", false) {
                out["outline"] = json!(true);
                out["outline_color"] = color(rgb("outline_color", 0));
                out["outline_width"] = json!(num(s, "outline_size").unwrap_or(2.0));
            }
            let align = text(s, "align");
            out["align"] = json!(if align.is_empty() { "left" } else { align });
            if flag(s, "extents", false) && flag(s, "extents_wrap", true) {
                out["wrap_width"] = json!(num(s, "extents_cx").unwrap_or(0.0).round() as i64);
            }
            out["from_file"] = json!(flag(s, "read_from_file", false));
            out["file"] = json!(text(s, "file"));
            if !text(s, "valign").is_empty() && text(s, "valign") != "top" {
                self.report
                    .changed(name, "vertical alignment inside a text box isn't available");
            }
        } else {
            let c1 = abgr(num(s, "color1").map_or(0xffff_ffff, |v| v as u64));
            let c2 = abgr(num(s, "color2").map_or(0xffff_ffff, |v| v as u64));
            out["color"] = color(c1);
            if c1 != c2 {
                out["gradient"] = json!(true);
                out["gradient_color"] = color(c2);
            }
            out["outline"] = json!(flag(s, "outline", false));
            out["shadow"] = json!(flag(s, "drop_shadow", false));
            out["from_file"] = json!(flag(s, "from_file", false));
            out["file"] = json!(text(s, "text_file"));
            if flag(s, "word_wrap", false) {
                out["wrap_width"] = json!(num(s, "custom_width").unwrap_or(0.0).round() as i64);
            }
        }
        out
    }

    /// The collection's current transition.
    fn transition(&mut self, doc: &Value) -> Transition {
        let name = text(doc, "current_transition");
        let duration_ms = int(doc, "transition_duration")
            .unwrap_or(300)
            .clamp(0, 20_000) as u32;
        let custom: Vec<&Value> = doc
            .get("transitions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .collect();
        for t in &custom {
            if text(t, "name") != name {
                self.report.skipped(
                    format!("Transition \"{}\"", text(t, "name")),
                    "a setup has one transition; only the current one was imported",
                );
            }
        }
        let kind = match name {
            "Cut" => TransitionKind::Cut,
            "Fade" | "" => TransitionKind::Fade,
            _ => match custom.iter().find(|t| text(t, "name") == name) {
                Some(t) => self.transition_kind(t, name),
                None => TransitionKind::Fade,
            },
        };
        Transition {
            duration_ms: if kind == TransitionKind::Cut {
                0
            } else {
                duration_ms
            },
            kind,
            moves: None,
            sound: None,
        }
    }

    fn transition_kind(&mut self, t: &Value, name: &str) -> TransitionKind {
        let s = t.get("settings").cloned().unwrap_or_default();
        let direction = match text(&s, "direction") {
            "right" => Direction::Right,
            "up" => Direction::Up,
            "down" => Direction::Down,
            _ => Direction::Left,
        };
        match text(t, "id") {
            "fade_transition" => TransitionKind::Fade,
            "cut_transition" => TransitionKind::Cut,
            "fade_to_color_transition" => TransitionKind::FadeToColor {
                color: abgr(num(&s, "color").map_or(0xff00_0000, |v| v as u64)),
            },
            "slide_transition" => TransitionKind::Slide { direction },
            "swipe_transition" => TransitionKind::Swipe { direction },
            "wipe_transition" => {
                self.report.changed(
                    format!("Transition \"{name}\""),
                    "became a straight wipe (OBS's wipe images aren't used)",
                );
                TransitionKind::Wipe {
                    direction: Direction::Left,
                    softness: num(&s, "luma_softness").unwrap_or(0.1).clamp(0.0, 1.0) as f32,
                }
            }
            "obs_stinger_transition" => {
                // OBS counts the point in ms or in frames; frames are taken at 60 fps.
                let point = num(&s, "transition_point").unwrap_or(0.0);
                let point_ms = if int(&s, "tp_type") == Some(1) {
                    point * 1000.0 / 60.0
                } else {
                    point
                };
                TransitionKind::Stinger {
                    file: text(&s, "path").to_owned(),
                    point_ms: point_ms.max(0.0) as u32,
                }
            }
            _ => {
                self.report.skipped(
                    format!("Transition \"{name}\""),
                    "this transition isn't available; Fade is used",
                );
                TransitionKind::Fade
            }
        }
    }
}
