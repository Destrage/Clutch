//! Project data model. Plain data: all mutation happens through engine commands.

use estream_core::{
    BlendMode, CanvasId, Crop, ItemId, ItemTransform, Rational, Rgba8, SceneId, SourceId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub canvases: Vec<Canvas>,
    /// All scenes, in display order (each belongs to one canvas).
    pub scenes: Vec<Scene>,
    pub sources: Vec<SourceDef>,
    #[serde(default)]
    pub audio: ProjectAudio,
    /// Transition used when the program scene changes.
    #[serde(default)]
    pub transition: crate::Transition,
    /// Macros and their triggers.
    #[serde(default, skip_serializing_if = "crate::Automation::is_empty")]
    pub automation: crate::Automation,
    /// Soundboard pads and pages.
    #[serde(default, skip_serializing_if = "crate::Soundboard::is_empty")]
    pub soundboard: crate::Soundboard,
    /// Stream variables, in the order the Variables panel lists them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<crate::Variable>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub id: CanvasId,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    /// The solid background, or the first color of `background_paint` (what older versions
    /// show).
    #[serde(default = "default_background")]
    pub background: Rgba8,
    /// A gradient background, drawn under every item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_paint: Option<estream_core::Paint>,
    #[serde(default)]
    pub active_scene: Option<SceneId>,
    /// Switches to its same-named scene when another following canvas switches scenes.
    #[serde(default = "yes")]
    pub follow_scenes: bool,
}

fn default_background() -> Rgba8 {
    Rgba8::BLACK
}

impl Canvas {
    pub fn new(name: impl Into<String>, width: u32, height: u32, fps: Rational) -> Self {
        Self {
            id: CanvasId::new(),
            name: name.into(),
            width,
            height,
            fps,
            background: Rgba8::BLACK,
            background_paint: None,
            active_scene: None,
            follow_scenes: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: SceneId,
    pub name: String,
    pub canvas: CanvasId,
    /// Items in z-order, bottom first.
    #[serde(default)]
    pub items: Vec<SceneItem>,
}

impl Scene {
    pub fn new(name: impl Into<String>, canvas: CanvasId) -> Self {
        Self {
            id: SceneId::new(),
            name: name.into(),
            canvas,
            items: Vec::new(),
        }
    }

    pub fn find_item(&self, id: ItemId) -> Option<&SceneItem> {
        find_in(&self.items, id)
    }

    pub fn find_item_mut(&mut self, id: ItemId) -> Option<&mut SceneItem> {
        find_in_mut(&mut self.items, id)
    }

    /// Returns `(parent group, index within parent)` of an item.
    pub fn locate_item(&self, id: ItemId) -> Option<(Option<ItemId>, usize)> {
        locate_in(&self.items, None, id)
    }

    /// The child list of `parent` (or the scene root when `None`).
    pub fn children_mut(&mut self, parent: Option<ItemId>) -> Option<&mut Vec<SceneItem>> {
        match parent {
            None => Some(&mut self.items),
            Some(pid) => match &mut self.find_item_mut(pid)?.content {
                ItemContent::Group { items } => Some(items),
                ItemContent::Source { .. } => None,
            },
        }
    }

    /// Visits every item depth-first (parents before children).
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a SceneItem)) {
        fn rec<'a>(items: &'a [SceneItem], f: &mut impl FnMut(&'a SceneItem)) {
            for item in items {
                f(item);
                if let ItemContent::Group { items } = &item.content {
                    rec(items, f);
                }
            }
        }
        rec(&self.items, f);
    }
}

fn find_in(items: &[SceneItem], id: ItemId) -> Option<&SceneItem> {
    items.iter().find_map(|item| {
        if item.id == id {
            Some(item)
        } else if let ItemContent::Group { items } = &item.content {
            find_in(items, id)
        } else {
            None
        }
    })
}

fn find_in_mut(items: &mut [SceneItem], id: ItemId) -> Option<&mut SceneItem> {
    for item in items {
        if item.id == id {
            return Some(item);
        }
        if let ItemContent::Group { items } = &mut item.content
            && let Some(found) = find_in_mut(items, id)
        {
            return Some(found);
        }
    }
    None
}

fn locate_in(
    items: &[SceneItem],
    parent: Option<ItemId>,
    id: ItemId,
) -> Option<(Option<ItemId>, usize)> {
    for (index, item) in items.iter().enumerate() {
        if item.id == id {
            return Some((parent, index));
        }
        if let ItemContent::Group { items } = &item.content
            && let Some(found) = locate_in(items, Some(item.id), id)
        {
            return Some(found);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ItemContent {
    Source { source: SourceId },
    Group { items: Vec<SceneItem> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneItem {
    pub id: ItemId,
    /// Optional display name override (groups always use this).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub content: ItemContent,
    #[serde(default)]
    pub transform: ItemTransform,
    #[serde(default)]
    pub crop: Crop,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend: BlendMode,
    /// What fills the rest of the bounding box when the source is fitted inside it.
    #[serde(default, skip_serializing_if = "ItemFill::is_none")]
    pub fill: ItemFill,
    /// Shapes that make parts of the item transparent, and edge effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<crate::ItemMask>,
    /// Show and hide animations, and whether the item moves between scenes.
    #[serde(default, skip_serializing_if = "crate::ItemAnimations::is_default")]
    pub animations: crate::ItemAnimations,
}

/// Fills the part of an item's bounding box that a fitted source leaves empty (the bars above
/// and below a 16:9 game on a vertical canvas). Only drawn with [`BoundsMode::Fit`].
///
/// [`BoundsMode::Fit`]: estream_core::BoundsMode::Fit
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemFill {
    #[default]
    None,
    /// A blurred, enlarged and dimmed copy of the same source frame (each value 0..1).
    Frosted {
        blur: f32,
        dim: f32,
        saturation: f32,
    },
    /// A solid color or a gradient.
    Paint { paint: estream_core::Paint },
}

impl ItemFill {
    /// What choosing Frosted starts from.
    pub const FROSTED: Self = Self::Frosted {
        blur: 0.6,
        dim: 0.25,
        saturation: 0.9,
    };

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

impl SceneItem {
    pub fn source(source: SourceId) -> Self {
        Self::with_content(ItemContent::Source { source })
    }

    pub fn group(name: impl Into<String>, items: Vec<SceneItem>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::with_content(ItemContent::Group { items })
        }
    }

    fn with_content(content: ItemContent) -> Self {
        Self {
            id: ItemId::new(),
            name: None,
            content,
            transform: ItemTransform::default(),
            crop: Crop::NONE,
            visible: true,
            locked: false,
            opacity: 1.0,
            blend: BlendMode::Normal,
            fill: ItemFill::None,
            mask: None,
            animations: crate::ItemAnimations::default(),
        }
    }

    pub fn source_id(&self) -> Option<SourceId> {
        match self.content {
            ItemContent::Source { source } => Some(source),
            ItemContent::Group { .. } => None,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self.content, ItemContent::Group { .. })
    }

    /// True if `id` is this item or one of its descendants.
    pub fn contains(&self, id: ItemId) -> bool {
        self.id == id
            || match &self.content {
                ItemContent::Group { items } => items.iter().any(|i| i.contains(id)),
                ItemContent::Source { .. } => false,
            }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceDef {
    pub id: SourceId,
    pub name: String,
    /// Source type identifier, e.g. `"color"`, `"display_capture"`.
    pub kind: String,
    #[serde(default)]
    pub settings: serde_json::Value,
    /// Mixer settings (used by source types that produce audio).
    #[serde(default, skip_serializing_if = "AudioConfig::is_default")]
    pub audio: AudioConfig,
    /// Video filters, applied in order wherever the source appears.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FilterDef>,
    /// Settings bound to stream variables (setting key to variable).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub bindings: std::collections::BTreeMap<String, estream_core::VariableId>,
    /// Every recording also writes this source to a file of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub record: bool,
}

/// How a source is monitored (heard locally by the streamer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Monitoring {
    #[default]
    Off,
    /// Heard locally, not sent to outputs.
    MonitorOnly,
    /// Heard locally and sent to outputs.
    MonitorAndOutput,
}

/// One filter in a source's audio or video chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilterDef {
    pub id: String,
    pub kind: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub settings: serde_json::Value,
}

/// Audio filters use the common filter shape.
pub type AudioFilterDef = FilterDef;

/// Per-source mixer settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub volume_db: f32,
    pub muted: bool,
    /// 0 = left, 0.5 = center, 1 = right.
    pub balance: f32,
    pub mono: bool,
    pub sync_offset_ms: u32,
    pub monitoring: Monitoring,
    /// Bitmask of output tracks 1–6 (bit 0 = track 1).
    pub tracks: u8,
    /// Mixed in every scene (global audio devices).
    pub global: bool,
    pub filters: Vec<AudioFilterDef>,
    /// Push to talk (or push to mute): a key that opens or closes the source. A gate on top
    /// of volume and mute, which it never changes. Off when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_to_talk: Option<PushToTalk>,
}

/// Push to talk settings of an audio source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PushToTalk {
    /// The key's name, as in [`Chord`] (e.g. "V", "F13", "CapsLock").
    pub key: String,
    pub mode: TalkMode,
    /// How long the source stays open after the key is let go, so the end of a word isn't cut.
    pub release_ms: u32,
}

impl Default for PushToTalk {
    fn default() -> Self {
        Self {
            key: String::new(),
            mode: TalkMode::Talk,
            release_ms: 200,
        }
    }
}

/// Whether holding the key opens the source or closes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalkMode {
    /// Heard only while the key is held.
    #[default]
    Talk,
    /// Heard unless the key is held.
    Mute,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            volume_db: 0.0,
            muted: false,
            balance: 0.5,
            mono: false,
            sync_offset_ms: 0,
            monitoring: Monitoring::Off,
            tracks: 0b11_1111,
            global: false,
            filters: Vec::new(),
            push_to_talk: None,
        }
    }
}

impl AudioConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Project-wide audio settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectAudio {
    /// Monitoring output device id (empty = system default).
    pub monitor_device: String,
}

impl SourceDef {
    pub fn new(
        name: impl Into<String>,
        kind: impl Into<String>,
        settings: serde_json::Value,
    ) -> Self {
        Self {
            id: SourceId::new(),
            name: name.into(),
            kind: kind.into(),
            settings,
            audio: AudioConfig::default(),
            filters: Vec::new(),
            bindings: Default::default(),
            record: false,
        }
    }
}

impl Project {
    /// A new project with one canvas and one empty, active scene.
    pub fn new_default(width: u32, height: u32, fps: Rational) -> Self {
        let mut canvas = Canvas::new("Main", width, height, fps);
        let scene = Scene::new("Scene", canvas.id);
        canvas.active_scene = Some(scene.id);
        Self {
            canvases: vec![canvas],
            scenes: vec![scene],
            sources: Vec::new(),
            audio: ProjectAudio::default(),
            transition: crate::Transition::default(),
            automation: crate::Automation::default(),
            soundboard: crate::Soundboard::default(),
            variables: Vec::new(),
        }
    }

    pub fn canvas(&self, id: CanvasId) -> Option<&Canvas> {
        self.canvases.iter().find(|c| c.id == id)
    }

    pub fn canvas_mut(&mut self, id: CanvasId) -> Option<&mut Canvas> {
        self.canvases.iter_mut().find(|c| c.id == id)
    }

    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    pub fn scene_mut(&mut self, id: SceneId) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }

    pub fn source(&self, id: SourceId) -> Option<&SourceDef> {
        self.sources.iter().find(|s| s.id == id)
    }

    pub fn source_mut(&mut self, id: SourceId) -> Option<&mut SourceDef> {
        self.sources.iter_mut().find(|s| s.id == id)
    }

    pub fn scenes_of(&self, canvas: CanvasId) -> impl Iterator<Item = &Scene> {
        self.scenes.iter().filter(move |s| s.canvas == canvas)
    }

    /// All `(scene, item)` pairs that reference `source`.
    pub fn items_using(&self, source: SourceId) -> Vec<(SceneId, ItemId)> {
        let mut out = Vec::new();
        for scene in &self.scenes {
            scene.walk(&mut |item| {
                if item.source_id() == Some(source) {
                    out.push((scene.id, item.id));
                }
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_from_older_versions_have_no_fill() {
        let item = SceneItem::source(SourceId::new());
        let mut json = serde_json::to_value(&item).unwrap();
        assert!(json.get("fill").is_none(), "no fill isn't written");
        json.as_object_mut().unwrap().remove("fill");
        let back: SceneItem = serde_json::from_value(json).unwrap();
        assert_eq!(back.fill, ItemFill::None);

        let mut frosted = item.clone();
        frosted.fill = ItemFill::FROSTED;
        let json = serde_json::to_value(&frosted).unwrap();
        assert_eq!(json["fill"]["kind"], "frosted");
        assert_eq!(serde_json::from_value::<SceneItem>(json).unwrap(), frosted);
    }

    #[test]
    fn nested_lookup_and_location() {
        let src = SourceId::new();
        let child = SceneItem::source(src);
        let child_id = child.id;
        let group = SceneItem::group("G", vec![SceneItem::source(src), child]);
        let group_id = group.id;
        let mut scene = Scene::new("S", CanvasId::new());
        scene.items.push(SceneItem::source(src));
        scene.items.push(group);

        assert_eq!(scene.locate_item(child_id), Some((Some(group_id), 1)));
        assert_eq!(scene.locate_item(group_id), Some((None, 1)));
        assert!(scene.find_item(group_id).unwrap().contains(child_id));
        assert_eq!(scene.children_mut(Some(group_id)).unwrap().len(), 2);

        let mut count = 0;
        scene.walk(&mut |_| count += 1);
        assert_eq!(count, 4);
    }

    #[test]
    fn push_to_talk_round_trips_and_is_off_in_older_files() {
        let off = AudioConfig::default();
        let json = serde_json::to_value(&off).unwrap();
        assert!(json.get("push_to_talk").is_none(), "off isn't written");
        let back: AudioConfig = serde_json::from_value(json).unwrap();
        assert_eq!(back.push_to_talk, None);

        let on = AudioConfig {
            push_to_talk: Some(PushToTalk {
                key: "V".into(),
                mode: TalkMode::Mute,
                release_ms: 350,
            }),
            ..AudioConfig::default()
        };
        let json = serde_json::to_value(&on).unwrap();
        assert_eq!(json["push_to_talk"]["mode"], "mute");
        assert_eq!(serde_json::from_value::<AudioConfig>(json).unwrap(), on);

        // A key alone takes the other defaults.
        let p: PushToTalk = serde_json::from_value(serde_json::json!({ "key": "F13" })).unwrap();
        assert_eq!((p.mode, p.release_ms), (TalkMode::Talk, 200));
    }
}
