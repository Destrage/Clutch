//! Stream templates: finished scene sets (Starting Soon, Live, Be Right Back, Ending) built
//! into the app, each with a horizontal, a vertical and a wide layout. Every word, color and image on
//! a template page comes from a stream variable, bound through the page's `clutch.json`.
//!
//! A template is a folder under `apps/estream/templates/<id>/`: `template.json` (name, scenes,
//! the items of each scene per orientation, the transition) and one folder per page with its
//! `index.html` and `clutch.json`. Files under `templates/shared/` are shared by all templates
//! (served at `/templates/shared/...`). The build embeds the folder; [`install`] writes it out
//! and sources refer to pages as `template:<id>/<page>/index.html`.

use estream_capture::media::page_fields::{self, Manifest, TEMPLATE_PREFIX};
use estream_core::{Alignment, BoundsMode, CanvasId, ItemTransform, SceneId, SourceId};
use estream_engine::Command;
use estream_project::{
    ItemAnimations, ItemMask, Macro, Project, Scene, SceneItem, SourceDef, Step, Transition,
    Trigger, Variable,
};
use glam::Vec2;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/templates.rs"));
}

/// The size template layouts are written for, by orientation.
const HORIZONTAL: Vec2 = Vec2::new(1920.0, 1080.0);
const VERTICAL: Vec2 = Vec2::new(1080.0, 1920.0);
/// The wide layout is drawn at 21:9; spots keep their distance to an edge on other wide shapes.
const WIDE: Vec2 = Vec2::new(2560.0, 1080.0);

/// Writes the built-in templates to `root` unless the same ones are already there.
pub fn install(root: &Path) -> std::io::Result<()> {
    let stamp = root.join(".stamp");
    if std::fs::read_to_string(&stamp).is_ok_and(|s| s == embedded::STAMP) {
        return Ok(());
    }
    if root.exists() {
        std::fs::remove_dir_all(root)?;
    }
    for (rel, bytes) in embedded::FILES {
        let path = root.join(rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, bytes)?;
    }
    std::fs::write(stamp, embedded::STAMP)
}

fn file(rel: &str) -> Option<&'static [u8]> {
    embedded::FILES
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, b)| *b)
}

/// A template as `template.json` describes it.
#[derive(Clone, Debug, Deserialize)]
pub struct Template {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The scene transition, with "Move matching items" set the way the look wants it.
    pub transition: Transition,
    pub scenes: Vec<SceneSpec>,
    /// Masks and animations slots name (`"mask": "circle"`).
    #[serde(default)]
    pub masks: HashMap<String, ItemMask>,
    #[serde(default)]
    pub animations: HashMap<String, ItemAnimations>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SceneSpec {
    /// Starting Soon, Live, …; also how macros find them.
    pub role: Role,
    pub name: String,
    /// Items bottom to top, for a horizontal and a vertical canvas.
    pub h: Vec<Slot>,
    pub v: Vec<Slot>,
    /// The scene laid out for a setup without a camera (no camera slot), when the look has
    /// one; otherwise the chat takes the camera's spot where the scene shows no chat.
    #[serde(default)]
    pub h_no_camera: Option<Vec<Slot>>,
    #[serde(default)]
    pub v_no_camera: Option<Vec<Slot>>,
    /// The same for a canvas wider than 2:1.
    pub w: Vec<Slot>,
    #[serde(default)]
    pub w_no_camera: Option<Vec<Slot>>,
}

/// Which of a scene's layouts a canvas gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Horizontal,
    Vertical,
    Wide,
}

impl Shape {
    fn of(width: u32, height: u32) -> Self {
        if height > width {
            Self::Vertical
        } else if crate::presets::is_wide(width, height) {
            Self::Wide
        } else {
            Self::Horizontal
        }
    }

    /// The size its rects are in.
    fn base(self) -> Vec2 {
        match self {
            Self::Horizontal => HORIZONTAL,
            Self::Vertical => VERTICAL,
            Self::Wide => WIDE,
        }
    }
}

impl SceneSpec {
    /// The layout for `shape`, and the one it has for no camera.
    fn layout(&self, shape: Shape) -> (&[Slot], Option<&[Slot]>) {
        let (all, no_camera) = match shape {
            Shape::Horizontal => (&self.h, &self.h_no_camera),
            Shape::Vertical => (&self.v, &self.v_no_camera),
            Shape::Wide => (&self.w, &self.w_no_camera),
        };
        (all, no_camera.as_deref())
    }
}

/// How a layout lands on a canvas, the way `template.js` scales the pages: one scale for both
/// axes, so nothing is stretched. The horizontal and vertical layouts sit in the middle; the
/// wide one is as wide as the canvas.
struct Fit {
    shape: Shape,
    canvas: Vec2,
    scale: f32,
}

impl Fit {
    fn new(width: u32, height: u32) -> Self {
        let shape = Shape::of(width, height);
        let canvas = Vec2::new(width as f32, height as f32);
        let ratio = canvas / shape.base();
        let scale = match shape {
            Shape::Wide => ratio.y,
            _ => ratio.min_element(),
        };
        Self {
            shape,
            canvas,
            scale,
        }
    }

    /// Whether `rect` is a layer over the whole canvas.
    fn covers(&self, rect: [f32; 4]) -> bool {
        let base = self.shape.base();
        rect[2] >= base.x && rect[3] >= base.y
    }

    /// Position and size of `rect` on the canvas.
    fn place(&self, rect: [f32; 4], anchor: Anchor) -> (Vec2, Vec2) {
        if self.covers(rect) {
            return (Vec2::ZERO, self.canvas);
        }
        let spare = self.canvas - self.shape.base() * self.scale;
        let share = match (self.shape, anchor) {
            (Shape::Wide, Anchor::Left) => 0.0,
            (Shape::Wide, Anchor::Right) => 1.0,
            _ => 0.5,
        };
        let [x, y, w, h] = rect;
        (
            Vec2::new(x, y) * self.scale + spare * Vec2::new(share, 0.5),
            Vec2::new(w, h) * self.scale,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Starting,
    Live,
    Brb,
    Ending,
}

/// One item of a scene: a template page, or a spot for one of the user's sources.
#[derive(Clone, Debug, Deserialize)]
pub struct Slot {
    pub slot: SlotKind,
    /// For pages: the page folder. The same page in several scenes is one source, so it moves
    /// between them.
    #[serde(default)]
    pub page: Option<String>,
    /// x, y, width, height in the layout's pixels (1920x1080, 1080x1920 or 2560x1080).
    pub rect: [f32; 4],
    /// In a wide layout: the edge (or middle) it keeps its distance to.
    #[serde(default)]
    pub anchor: Anchor,
    /// The name of one of the template's masks.
    #[serde(default)]
    pub mask: Option<String>,
    /// The name of one of the template's animations.
    #[serde(default)]
    pub animations: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Page,
    Camera,
    Game,
    Chat,
    Alerts,
}

/// Every built-in template, in the order they're offered.
pub fn all() -> Vec<Template> {
    let mut out: Vec<Template> = embedded::FILES
        .iter()
        .filter_map(|(rel, bytes)| {
            let id = rel.strip_suffix("/template.json")?;
            let mut t: Template = serde_json::from_slice(bytes)
                .map_err(|e| tracing::warn!(template = id, error = %e, "template can't be read"))
                .ok()?;
            t.id = id.to_owned();
            Some(t)
        })
        .collect();
    let order = ["frost", "neon", "arena", "clean"];
    out.sort_by_key(|t| order.iter().position(|o| *o == t.id).unwrap_or(order.len()));
    out
}

/// The template `id` (or named `id`, any case).
pub fn find(id: &str) -> Option<Template> {
    let id = id.trim();
    all()
        .into_iter()
        .find(|t| t.id.eq_ignore_ascii_case(id) || t.name.eq_ignore_ascii_case(id))
}

/// The page fields of page folder `page` of template `id`.
fn manifest(id: &str, page: &str) -> Result<Manifest, String> {
    let bytes = file(&format!("{id}/{page}/{}", page_fields::MANIFEST))
        .ok_or_else(|| format!("the page “{page}” of “{id}” has no clutch.json"))?;
    Manifest::parse(&String::from_utf8_lossy(bytes))
}

/// What adding a template to a canvas changes.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub variables: Vec<Variable>,
    pub sources: Vec<SourceDef>,
    pub scenes: Vec<Scene>,
    pub transition: Option<Transition>,
    pub macros: Vec<Macro>,
    /// The setup has no camera: pages hide the ring drawn around its spot and load the look's
    /// `no-camera.css`.
    pub hide_rings: bool,
}

/// A page's CSS without a camera: the template's `no-camera.css` (its no-camera layout; a
/// missing file changes nothing), the browser source's default, and the camera's ring hidden.
fn no_camera_css(id: &str) -> String {
    format!(
        "@import url(\"/templates/{id}/no-camera.css\"); body {{ background-color: \
         rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }} .ring {{ display: none; }}"
    )
}

impl Plan {
    /// The changes as one batch: one undo step.
    pub fn command(&self, project: &Project) -> Command {
        let mut commands = Vec::new();
        for v in &self.variables {
            commands.push(Command::AddVariable {
                variable: v.clone(),
                index: usize::MAX,
            });
        }
        for s in &self.sources {
            commands.push(Command::AddSource {
                source: s.clone(),
                index: usize::MAX,
            });
        }
        for s in &self.scenes {
            commands.push(Command::AddScene {
                scene: s.clone(),
                index: usize::MAX,
            });
        }
        if let Some(t) = &self.transition {
            commands.push(Command::SetTransition {
                transition: t.clone(),
            });
        }
        if !self.macros.is_empty() {
            let mut automation = project.automation.clone();
            automation.macros.extend(self.macros.iter().cloned());
            commands.push(Command::SetAutomation { automation });
        }
        Command::Batch { commands }
    }

    /// The changes made straight to `project` (a setup being made, not yet open).
    pub fn apply(self, project: &mut Project) {
        project.variables.extend(self.variables);
        project.sources.extend(self.sources);
        project.scenes.extend(self.scenes);
        if let Some(t) = self.transition {
            project.transition = t;
        }
        project.automation.macros.extend(self.macros);
    }
}

/// What to do besides the scenes.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Set the setup's transition to the template's (with its moves).
    pub transition: bool,
    /// Add the starter macros, switched off.
    pub macros: bool,
    /// Place the user's camera. Off (or with no camera in the setup) the look's no-camera
    /// layout is used.
    pub camera: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            transition: true,
            macros: true,
            camera: true,
        }
    }
}

/// The template's scenes for `canvas` of `project`: its pages as browser sources with their
/// fields bound to the setup's variables (made when missing), the user's camera, game capture,
/// chat and alerts placed in their spots (game capture, chat and alerts are made when the
/// setup has none; a missing camera leaves its spot empty).
pub fn plan(
    project: &Project,
    canvas: CanvasId,
    template: &Template,
    options: Options,
) -> Result<Plan, String> {
    let c = project
        .canvas(canvas)
        .ok_or("that canvas no longer exists")?;
    let fit = Fit::new(c.width, c.height);
    let mut out = Plan::default();
    // Variables as the plan goes: the setup's, then the ones made here.
    let mut vars: Vec<Variable> = project.variables.clone();
    let mut pages: HashMap<String, SourceId> = HashMap::new();
    let mut users: HashMap<SlotKind, Option<SourceId>> = HashMap::new();
    // With no camera, the chat takes the camera's spot on scenes that don't show it already,
    // shaped like the template's chat and with the ring around the spot hidden.
    let no_camera = !options.camera || !project.sources.iter().any(|s| s.kind == "camera");
    let chat_aspect = template
        .scenes
        .iter()
        .flat_map(|s| s.layout(fit.shape).0)
        .find(|s| s.slot == SlotKind::Chat)
        .map_or(0.72, |s| s.rect[2] / s.rect[3].max(1.0));
    out.hide_rings = no_camera;

    for spec in &template.scenes {
        let mut scene = Scene::new(scene_name(project, canvas, &spec.name), canvas);
        let slots = match spec.layout(fit.shape) {
            (_, Some(own)) if no_camera => own,
            (all, _) => all,
        };
        let shows_chat = slots.iter().any(|s| s.slot == SlotKind::Chat);
        for slot in slots {
            let chat_for_camera = slot.slot == SlotKind::Camera && no_camera && !shows_chat;
            if slot.slot == SlotKind::Camera && no_camera && !chat_for_camera {
                continue;
            }
            let kind = if chat_for_camera {
                SlotKind::Chat
            } else {
                slot.slot
            };
            let [mut x, y, mut w, h] = slot.rect;
            if chat_for_camera {
                let width = h * chat_aspect;
                x += (w - width) / 2.0;
                w = width;
            }
            let (position, bounds) = fit.place([x, y, w, h], slot.anchor);
            let source = match kind {
                SlotKind::Page => {
                    let page = slot.page.as_deref().ok_or("a page slot names no page")?;
                    match pages.get(page) {
                        Some(id) => *id,
                        None => {
                            let def =
                                page_source(template, page, bounds, project, &mut vars, &mut out)?;
                            let id = def.id;
                            out.sources.push(def);
                            pages.insert(page.to_owned(), id);
                            id
                        }
                    }
                }
                _ => {
                    let found = *users
                        .entry(kind)
                        .or_insert_with(|| user_source(project, kind, bounds, &mut out));
                    match found {
                        Some(id) => id,
                        None => continue,
                    }
                }
            };
            let mut item = SceneItem::source(source);
            // A full-canvas layer (alerts, a page background) has nothing to place, and
            // unlocked it would catch every click meant for the items below it.
            item.locked = fit.covers(slot.rect);
            item.transform = ItemTransform {
                position,
                bounds_mode: match kind {
                    SlotKind::Page => BoundsMode::Stretch,
                    SlotKind::Camera => BoundsMode::Fill,
                    _ => BoundsMode::Fit,
                },
                bounds,
                bounds_alignment: Alignment::Center,
                ..Default::default()
            };
            if let Some(name) = &slot.mask {
                let mask = template
                    .masks
                    .get(name)
                    .ok_or_else(|| format!("there's no mask “{name}” in {}", template.name))?;
                let mut mask = mask.clone();
                if chat_for_camera {
                    // A card, not a circle: chat is text.
                    for s in &mut mask.shapes {
                        if let estream_project::MaskGeometry::Rect { radius, .. } = &mut s.geometry
                        {
                            *radius = radius.min(26.0);
                        }
                    }
                }
                item.mask = Some(scale_mask(&mask, fit.scale));
            }
            if let Some(name) = &slot.animations {
                item.animations = *template
                    .animations
                    .get(name)
                    .ok_or_else(|| format!("there's no animation “{name}” in {}", template.name))?;
            }
            scene.items.push(item);
        }
        out.scenes.push(scene);
    }

    if options.transition {
        out.transition = Some(template.transition.clone());
    }
    if options.macros {
        out.macros = starter_macros(template, &out.scenes, &vars);
    }
    // Only the variables made here are new.
    out.variables = vars
        .into_iter()
        .filter(|v| !project.variables.iter().any(|p| p.id == v.id))
        .collect();
    Ok(out)
}

/// `mask` with its lengths (corner radii, feather, effects) scaled with the layout.
fn scale_mask(mask: &ItemMask, k: f32) -> ItemMask {
    let mut m = mask.clone();
    for s in &mut m.shapes {
        s.feather *= k;
        if let estream_project::MaskGeometry::Rect { radius, .. } = &mut s.geometry {
            *radius *= k;
        }
    }
    if let Some(b) = &mut m.effects.border {
        b.width *= k;
    }
    if let Some(g) = &mut m.effects.glow {
        g.size *= k;
    }
    if let Some(s) = &mut m.effects.shadow {
        s.offset *= k;
        s.softness *= k;
    }
    m
}

/// `wanted`, or `wanted 2`, … when the canvas has a scene called that.
fn scene_name(project: &Project, canvas: CanvasId, wanted: &str) -> String {
    let taken = |n: &str| {
        project
            .scenes
            .iter()
            .any(|s| s.canvas == canvas && s.name == n)
    };
    if !taken(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|i| format!("{wanted} {i}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| wanted.to_owned())
}

/// A browser source showing page `page`, its fields bound to variables of the same name.
fn page_source(
    template: &Template,
    page: &str,
    bounds: Vec2,
    project: &Project,
    vars: &mut Vec<Variable>,
    out: &mut Plan,
) -> Result<SourceDef, String> {
    let manifest = manifest(&template.id, page)?;
    let name = format!("{} · {}", template.name, title_case(page));
    let mut def = SourceDef::new(
        unique_source_name(project, out, &name),
        "browser",
        serde_json::json!({
            "file": format!("{TEMPLATE_PREFIX}{}/{page}/index.html", template.id),
            "width": bounds.x.round().clamp(16.0, 3840.0) as u32,
            "height": bounds.y.round().clamp(16.0, 3840.0) as u32,
            "fps": 30,
        }),
    );
    if out.hide_rings {
        def.settings["css"] = no_camera_css(&template.id).into();
    }
    for field in &manifest.fields {
        let Some(wanted) = field.suggested() else {
            continue;
        };
        let prop = field.property();
        let var = match vars.iter().find(|v| v.name == wanted) {
            Some(v) if crate::variables_ui::fits(&prop.kind, v) => v.id,
            other => {
                let name = if other.is_some() {
                    let mut p = project.clone();
                    p.variables.clone_from(vars);
                    crate::variables_ui::free_name(&p, wanted)
                } else {
                    wanted.to_owned()
                };
                let v = field.new_variable(&name);
                let id = v.id;
                vars.push(v);
                id
            }
        };
        def.bindings.insert(field.key(), var);
    }
    Ok(def)
}

/// The user's source for a spot, or a new one (game capture, chat, alerts) when the setup has
/// none. `None` for a missing camera.
fn user_source(
    project: &Project,
    kind: SlotKind,
    bounds: Vec2,
    out: &mut Plan,
) -> Option<SourceId> {
    let kinds: &[&str] = match kind {
        SlotKind::Camera => &["camera"],
        SlotKind::Game => &["game_capture", "window_capture", "display_capture"],
        SlotKind::Chat => &[crate::overlay::chat::KIND],
        SlotKind::Alerts => &[crate::overlay::alerts::KIND],
        SlotKind::Page => return None,
    };
    // In the order of `kinds`: a game capture before a screen capture.
    if let Some(s) = kinds
        .iter()
        .find_map(|k| project.sources.iter().find(|s| s.kind == *k))
    {
        return Some(s.id);
    }
    let def = match kind {
        SlotKind::Camera | SlotKind::Page => return None,
        SlotKind::Game if cfg!(windows) => SourceDef::new(
            "Game",
            "game_capture",
            serde_json::json!({ "mode": "auto", "cursor": false, "audio": false }),
        ),
        SlotKind::Game => SourceDef::new(
            "Screen",
            "display_capture",
            serde_json::json!({ "monitor": "", "cursor": true }),
        ),
        SlotKind::Chat => SourceDef::new(
            "Chat",
            crate::overlay::chat::KIND,
            serde_json::json!({
                "width": bounds.x.round().clamp(200.0, 1920.0) as u32,
                "height": bounds.y.round().clamp(200.0, 1920.0) as u32,
            }),
        ),
        SlotKind::Alerts => SourceDef::new(
            "Alerts",
            crate::overlay::alerts::KIND,
            serde_json::json!({
                "width": bounds.x.round().clamp(200.0, 3840.0) as u32,
                "height": bounds.y.round().clamp(200.0, 3840.0) as u32,
            }),
        ),
    };
    let id = def.id;
    out.sources.push(def);
    Some(id)
}

fn unique_source_name(project: &Project, out: &Plan, wanted: &str) -> String {
    let taken = |n: &str| {
        project.sources.iter().any(|s| s.name == n) || out.sources.iter().any(|s| s.name == n)
    };
    if !taken(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|i| format!("{wanted} {i}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| wanted.to_owned())
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Switched-off macros that go with the scenes: go Live when the Starting Soon countdown ends,
/// and back to Live when the Be Right Back one does.
fn starter_macros(template: &Template, scenes: &[Scene], vars: &[Variable]) -> Vec<Macro> {
    let scene_of = |role: Role| {
        template
            .scenes
            .iter()
            .position(|s| s.role == role)
            .and_then(|i| scenes.get(i))
            .map(|s| s.id)
    };
    let Some(live) = scene_of(Role::Live) else {
        return Vec::new();
    };
    let countdown = |name: &str| {
        vars.iter()
            .any(|v| v.name == name && v.kind() == estream_project::VarKind::Countdown)
            .then(|| name.to_owned())
    };
    let go_live = |name: &str, key: String, scene: SceneId| {
        let mut m = Macro::new(name);
        m.enabled = false;
        m.triggers.push(Trigger::CountdownFinished { key });
        m.steps.push(Step::SwitchScene { scene, cut: false });
        m
    };
    let mut out = Vec::new();
    if let Some(key) = countdown("starting") {
        out.push(go_live(
            &format!("{}: Live when the countdown ends", template.name),
            key,
            live,
        ));
    }
    if let Some(key) = countdown("brb") {
        out.push(go_live(
            &format!("{}: back to Live after the break", template.name),
            key,
            live,
        ));
    }
    out
}

/// The template on each of `canvases`, with `values` (variable name → value) set on the
/// variables it uses, as one command: one undo step. The starter macros come with the first
/// canvas only; with linked scene switching the other canvases follow it.
pub fn add(
    project: &Project,
    canvases: &[CanvasId],
    template: &Template,
    options: Options,
    values: &serde_json::Map<String, serde_json::Value>,
) -> Result<Command, String> {
    let mut work = project.clone();
    let mut all = Plan::default();
    for (i, &canvas) in canvases.iter().enumerate() {
        let options = Options {
            macros: options.macros && i == 0,
            transition: options.transition && i == 0,
            camera: options.camera,
        };
        let part = plan(&work, canvas, template, options)?;
        part.clone().apply(&mut work);
        all.variables.extend(part.variables);
        all.sources.extend(part.sources);
        all.scenes.extend(part.scenes);
        all.transition = all.transition.or(part.transition);
        all.macros.extend(part.macros);
    }
    let mut commands = vec![all.command(project)];
    for (name, value) in values {
        commands.push(Command::set_variable(&work, name, value)?);
    }
    Ok(Command::Batch { commands })
}

/// A new setup made from a template. `project` is the wizard's (its devices are kept, its
/// scenes make way for the template's); `vertical` adds a 9:16 canvas beside a 16:9 one,
/// with scene switching linked. Each canvas starts on Starting Soon. Without `camera` the
/// look's no-camera layout is used.
pub fn new_setup(
    mut project: Project,
    vertical: bool,
    template: &Template,
    camera: bool,
    values: &serde_json::Map<String, serde_json::Value>,
) -> Result<Project, String> {
    project.scenes.clear();
    project.automation.macros.clear();
    for c in &mut project.canvases {
        c.active_scene = None;
        c.follow_scenes = true;
    }
    if vertical {
        let fps = project
            .canvases
            .first()
            .map_or(estream_core::Rational::fps(30), |c| c.fps);
        project.canvases.push(estream_project::Canvas::new(
            "Vertical",
            VERTICAL.x as u32,
            VERTICAL.y as u32,
            fps,
        ));
    }
    let canvases: Vec<CanvasId> = project.canvases.iter().map(|c| c.id).collect();
    let options = Options {
        camera,
        ..Options::default()
    };
    add(&project, &canvases, template, options, values)?
        .apply(&mut project)
        .map_err(|e| e.to_string())?;
    for id in canvases {
        let first = project.scenes.iter().find(|s| s.canvas == id).map(|s| s.id);
        if let Some(c) = project.canvas_mut(id) {
            c.active_scene = first;
        }
    }
    Ok(project)
}

/// Copies template `id`'s pages into `dest/<page>/` to be edited. A page can only load files
/// from its own folder, so each gets its own copy of the shared styles, script and fonts, with
/// links made relative. Returns the page names.
pub fn copy_for_editing(id: &str, dest: &Path) -> std::io::Result<Vec<String>> {
    let text = |rel: &str| String::from_utf8_lossy(file(rel).unwrap_or_default()).into_owned();
    let base_css = text("shared/base.css").replace("/templates/shared/fonts/", "fonts/");
    let theme_css = text(&format!("{id}/theme.css"));
    let script = text("shared/template.js");
    let fonts: Vec<(&str, &[u8])> = embedded::FILES
        .iter()
        .filter_map(|(rel, bytes)| Some((rel.strip_prefix("shared/fonts/")?, *bytes)))
        .collect();
    let prefix = format!("{id}/");
    let mut pages: Vec<String> = embedded::FILES
        .iter()
        .filter_map(|(rel, _)| rel.strip_prefix(&prefix)?.strip_suffix("/index.html"))
        .map(str::to_owned)
        .collect();
    pages.sort();
    for page in &pages {
        let dir = dest.join(page);
        std::fs::create_dir_all(dir.join("fonts"))?;
        let page_prefix = format!("{id}/{page}/");
        for (rel, bytes) in embedded::FILES {
            let Some(name) = rel.strip_prefix(&page_prefix) else {
                continue;
            };
            if name == "index.html" {
                let html = String::from_utf8_lossy(bytes)
                    .replace("/templates/shared/base.css", "base.css")
                    .replace(&format!("/templates/{id}/theme.css"), "theme.css")
                    .replace("/templates/shared/template.js", "template.js");
                std::fs::write(dir.join(name), html)?;
            } else {
                std::fs::write(dir.join(name), bytes)?;
            }
        }
        std::fs::write(dir.join("base.css"), &base_css)?;
        std::fs::write(dir.join("theme.css"), &theme_css)?;
        std::fs::write(dir.join("template.js"), &script)?;
        for (name, bytes) in &fonts {
            std::fs::write(dir.join("fonts").join(name), bytes)?;
        }
    }
    Ok(pages)
}

/// The template a browser source's page comes from (`template:<id>/<page>/index.html`).
pub fn of_source(def: &SourceDef) -> Option<(String, String)> {
    let file = def.settings.get("file")?.as_str()?;
    let rest = file.strip_prefix(TEMPLATE_PREFIX)?;
    let mut parts = rest.split('/');
    let (id, page) = (parts.next()?, parts.next()?);
    Some((id.to_owned(), page.to_owned()))
}

/// A variable a template's pages use: its name, type and what it is for.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateVariable {
    pub name: String,
    pub kind: String,
    pub label: String,
}

/// The variables the template's pages are bound to (channel, topic, game, accent…), once each.
pub fn variables(template: &Template) -> Vec<TemplateVariable> {
    let mut out: Vec<TemplateVariable> = Vec::new();
    let mut pages: Vec<&str> = template
        .scenes
        .iter()
        .flat_map(|s| s.h.iter().chain(&s.v))
        .filter_map(|slot| slot.page.as_deref())
        .collect();
    pages.sort_unstable();
    pages.dedup();
    for page in pages {
        let Ok(manifest) = manifest(&template.id, page) else {
            continue;
        };
        for field in &manifest.fields {
            if let Some(name) = field.suggested()
                && !out.iter().any(|v| v.name == name)
            {
                out.push(TemplateVariable {
                    name: name.to_owned(),
                    kind: field.kind.clone(),
                    label: field.label.clone(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_core::Rational;

    fn project(w: u32, h: u32) -> Project {
        Project::new_default(w, h, Rational::new(60, 1))
    }

    #[test]
    fn every_template_reads_and_has_its_pages() {
        let all = all();
        assert_eq!(
            all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["frost", "neon", "arena", "clean"]
        );
        for t in &all {
            assert_eq!(t.scenes.len(), 4, "{}", t.id);
            assert!(t.transition.moves.is_some(), "{} moves items", t.id);
            for s in &t.scenes {
                for slot in s.h.iter().chain(&s.v).chain(&s.w) {
                    if let Some(page) = &slot.page {
                        manifest(&t.id, page).unwrap_or_else(|e| panic!("{}: {e}", t.id));
                        assert!(
                            file(&format!("{}/{page}/index.html", t.id)).is_some(),
                            "{}/{page}",
                            t.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_template_binds_shared_variables_and_reuses_the_setups() {
        let mut p = project(1920, 1080);
        // The user's own game is a choice: it is reused, not doubled.
        let mut game = Variable::new("game", estream_project::VarValue::Choice("Apex".into()));
        game.options = vec!["Apex".into(), "PUBG".into()];
        let game_id = game.id;
        p.variables.push(game);
        let canvas = p.canvases[0].id;
        let t = find("neon").expect("neon");
        let plan = plan(&p, canvas, &t, Options::default()).expect("plan");
        assert_eq!(plan.scenes.len(), 4);
        assert!(plan.variables.iter().all(|v| v.name != "game"));
        for name in ["channel", "topic", "starting", "brb"] {
            assert!(
                plan.variables.iter().any(|v| v.name == name),
                "{name} is made"
            );
        }
        let pages: Vec<_> = plan
            .sources
            .iter()
            .filter(|s| s.kind == "browser")
            .collect();
        assert!(pages.iter().all(|s| !s.bindings.is_empty()));
        assert!(
            pages
                .iter()
                .any(|s| s.bindings.values().any(|v| *v == game_id))
        );
        // A game capture (or screen), chat and alerts are made; there's no camera to place.
        assert!(
            plan.sources
                .iter()
                .any(|s| s.kind == crate::overlay::chat::KIND)
        );
        assert!(!plan.sources.iter().any(|s| s.kind == "camera"));
        // Ending has a layout of its own without the camera, so the chat doesn't take its spot,
        // and the pages hide the camera's ring.
        let chat = plan
            .sources
            .iter()
            .find(|s| s.kind == crate::overlay::chat::KIND)
            .unwrap()
            .id;
        assert_eq!(t.scenes[3].role, Role::Ending);
        assert!(t.scenes[3].h_no_camera.is_some());
        assert!(!plan.scenes[3].items.iter().any(
            |i| matches!(i.content, estream_project::ItemContent::Source { source } if source == chat)
        ));
        assert!(
            pages
                .iter()
                .all(|s| s.settings["css"] == no_camera_css(&t.id).as_str())
        );
        assert!(plan.transition.is_some());
        assert!(plan.macros.iter().all(|m| !m.enabled));
        // On the setup, every binding names a variable it has.
        let mut after = p.clone();
        plan.apply(&mut after);
        for s in &after.sources {
            for v in s.bindings.values() {
                assert!(after.variables.iter().any(|x| x.id == *v));
            }
        }
    }

    #[test]
    fn shared_items_move_between_scenes() {
        let mut p = project(1080, 1920);
        let cam = SourceDef::new("Webcam", "camera", serde_json::json!({}));
        let cam_id = cam.id;
        p.sources.push(cam);
        let canvas = p.canvases[0].id;
        for t in all() {
            let plan = plan(&p, canvas, &t, Options::default()).expect("plan");
            let with_cam = plan
                .scenes
                .iter()
                .filter(|s| s.items.iter().any(|i| i.source_id() == Some(cam_id)))
                .count();
            assert!(with_cam >= 2, "{}: the camera moves between scenes", t.id);
            // Vertical layouts stay inside the canvas.
            for s in &plan.scenes {
                for i in &s.items {
                    let end = i.transform.position + i.transform.bounds;
                    assert!(
                        i.transform.position.min_element() >= -1.0
                            && end.x <= 1081.0
                            && end.y <= 1921.0,
                        "{} {}: {:?}",
                        t.id,
                        s.name,
                        i.transform
                    );
                }
            }
        }
    }

    #[test]
    fn without_the_camera_the_no_camera_layout_is_used() {
        for (w, h) in [(1920, 1080), (1080, 1920), (2560, 1080)] {
            let shape = Shape::of(w, h);
            let mut p = project(w, h);
            let cam = SourceDef::new("Webcam", "camera", serde_json::json!({}));
            let cam_id = cam.id;
            p.sources.push(cam);
            let canvas = p.canvases[0].id;
            for t in all() {
                let options = Options {
                    camera: false,
                    ..Default::default()
                };
                let plan = plan(&p, canvas, &t, options).expect("plan");
                assert!(plan.hide_rings, "{}", t.id);
                for (spec, scene) in t.scenes.iter().zip(&plan.scenes) {
                    // The user's camera is left out, even though the setup has one.
                    assert!(
                        !scene.items.iter().any(|i| i.source_id() == Some(cam_id)),
                        "{} {}",
                        t.id,
                        spec.name
                    );
                    if let Some(slots) = spec.layout(shape).1 {
                        assert!(slots.iter().all(|s| s.slot != SlotKind::Camera));
                        // Each placed item sits where the no-camera layout puts its slot.
                        let placed: Vec<_> = scene
                            .items
                            .iter()
                            .map(|i| [i.transform.position.x, i.transform.position.y])
                            .collect();
                        for s in slots.iter().filter(|s| s.slot == SlotKind::Page) {
                            assert!(
                                placed.contains(&[s.rect[0], s.rect[1]]),
                                "{} {}: {:?}",
                                t.id,
                                spec.name,
                                s.rect
                            );
                        }
                    }
                    for i in &scene.items {
                        let end = i.transform.position + i.transform.bounds;
                        assert!(
                            i.transform.position.min_element() >= -1.0
                                && end.x <= w as f32 + 1.0
                                && end.y <= h as f32 + 1.0,
                            "{} {}: {:?}",
                            t.id,
                            spec.name,
                            i.transform
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_is_stretched_on_wide_and_odd_canvases() {
        let sizes = [
            (2560, 1080),
            (3440, 1440),
            (3840, 1600),
            (3840, 1080),
            (2200, 1080),
            (1440, 1080),
            (1080, 1080),
        ];
        for (w, h) in sizes {
            let mut p = project(w, h);
            let cam = SourceDef::new("Webcam", "camera", serde_json::json!({}));
            let cam_id = cam.id;
            p.sources.push(cam);
            let canvas = p.canvases[0].id;
            let fit = Fit::new(w, h);
            for t in all() {
                let plan = plan(&p, canvas, &t, Options::default()).expect("plan");
                for (spec, scene) in t.scenes.iter().zip(&plan.scenes) {
                    let slots = spec.layout(fit.shape).0;
                    let what = format!("{} {} at {w}x{h}", t.id, spec.name);
                    // Page backgrounds cover the canvas.
                    assert_eq!(scene.items.iter().filter(|i| i.locked).count(), {
                        slots.iter().filter(|s| fit.covers(s.rect)).count()
                    });
                    for i in &scene.items {
                        let (at, size) = (i.transform.position, i.transform.bounds);
                        let end = at + size;
                        assert!(
                            at.min_element() >= -1.0
                                && end.x <= w as f32 + 1.0
                                && end.y <= h as f32 + 1.0,
                            "{what}: {at} {size}"
                        );
                        if i.locked {
                            assert_eq!(size, fit.canvas, "{what}");
                        }
                        if i.source_id() == Some(cam_id) {
                            let slot = slots.iter().find(|s| s.slot == SlotKind::Camera);
                            let rect = slot.expect("a camera slot").rect;
                            let (is, was) = (size.x / size.y, rect[2] / rect[3]);
                            assert!((is - was).abs() < 0.01, "{what}: {is} {was}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn wide_spots_keep_to_their_edge() {
        let fit = Fit::new(3840, 1080);
        let rect = [2000.0, 200.0, 480.0, 700.0];
        let x = |a| fit.place(rect, a).0.x;
        // 1280 more than the layout's 2560.
        assert_eq!(x(Anchor::Left), 2000.0);
        assert_eq!(x(Anchor::Center), 2640.0);
        assert_eq!(x(Anchor::Right), 3280.0);
        // The picture in the middle of a square canvas, like the page.
        let square = Fit::new(1080, 1080);
        let (at, size) = square.place([0.0, 0.0, 960.0, 1080.0], Anchor::Left);
        assert_eq!((at.x, at.y), (0.0, 236.25));
        assert_eq!((size.x, size.y), (540.0, 607.5));
    }

    #[test]
    fn every_stinger_is_shipped_and_small() {
        for t in all() {
            if let estream_project::TransitionKind::Stinger { file: path, .. } = &t.transition.kind
            {
                let name = path.strip_prefix("template:").expect("a template path");
                let bytes = file(name).unwrap_or_else(|| panic!("{}: {name} is missing", t.id));
                assert!(
                    bytes.len() < 2 * 1024 * 1024,
                    "{}: the stinger is too big",
                    t.id
                );
            }
        }
    }

    #[test]
    fn scene_names_stay_unique_on_a_canvas() {
        let mut p = project(1920, 1080);
        let canvas = p.canvases[0].id;
        let t = find("clean").expect("clean");
        plan(&p, canvas, &t, Options::default())
            .expect("plan")
            .apply(&mut p);
        let again = plan(&p, canvas, &t, Options::default()).expect("plan");
        assert!(again.scenes.iter().all(|s| s.name.ends_with(" 2")));
    }

    #[test]
    fn a_new_setup_gets_both_canvases_one_set_of_variables_and_the_values() {
        let t = find("Frost").expect("frost");
        let names: Vec<String> = variables(&t).into_iter().map(|v| v.name).collect();
        for n in ["channel", "topic", "game", "accent", "starting", "brb"] {
            assert!(names.iter().any(|x| x == n), "{n} missing from {names:?}");
        }
        let mut values = serde_json::Map::new();
        values.insert("channel".into(), serde_json::json!("Destrage"));
        values.insert("topic".into(), serde_json::json!("Ranked grind"));
        let p = new_setup(project(1920, 1080), true, &t, true, &values).expect("setup");
        assert_eq!(p.canvases.len(), 2);
        assert_eq!((p.canvases[1].width, p.canvases[1].height), (1080, 1920));
        for c in &p.canvases {
            let scenes: Vec<_> = p.scenes.iter().filter(|s| s.canvas == c.id).collect();
            assert_eq!(scenes.len(), 4);
            assert_eq!(c.active_scene, Some(scenes[0].id));
            assert!(c.follow_scenes);
        }
        assert_eq!(
            p.variables.iter().filter(|v| v.name == "channel").count(),
            1
        );
        let shows = |n: &str| {
            estream_project::variables::named(&p.variables, n)
                .expect(n)
                .value
                .clone()
        };
        assert_eq!(
            shows("channel"),
            estream_project::VarValue::Text("Destrage".into())
        );
        assert_eq!(
            shows("topic"),
            estream_project::VarValue::Text("Ranked grind".into())
        );
        // Starter macros once, not per canvas.
        assert_eq!(p.automation.macros.len(), 2);
        assert_eq!(p.transition, t.transition);
        // A value the variable can't take is refused with its name.
        let mut bad = serde_json::Map::new();
        bad.insert("starting".into(), serde_json::json!("soon"));
        assert!(new_setup(project(1920, 1080), false, &t, true, &bad).is_err());
    }

    #[test]
    fn an_editable_copy_loads_only_from_its_own_folder() {
        let dest =
            std::env::temp_dir().join(format!("clutch-template-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let pages = copy_for_editing("frost", &dest).expect("copy");
        assert_eq!(pages, ["brb", "ending", "live", "plate", "starting"]);
        for page in &pages {
            let dir = dest.join(page);
            let html = std::fs::read_to_string(dir.join("index.html")).expect("html");
            assert!(!html.contains("/templates/"), "{page}: {html}");
            let css = std::fs::read_to_string(dir.join("base.css")).expect("css");
            assert!(!css.contains("/templates/"), "{page}");
            for f in ["clutch.json", "theme.css", "template.js", "fonts/Jost.ttf"] {
                assert!(dir.join(f).is_file(), "{page}/{f}");
            }
        }
        let _ = std::fs::remove_dir_all(&dest);
        let def = SourceDef::new(
            "x",
            "browser",
            serde_json::json!({ "file": "template:neon/live/index.html" }),
        );
        assert_eq!(of_source(&def), Some(("neon".into(), "live".into())));
    }
}
