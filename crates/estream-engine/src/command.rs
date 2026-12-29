//! The command bus vocabulary. Every project mutation is a [`Command`]; applying
//! one yields its exact inverse, which powers undo/redo and atomic batches.

use estream_core::{
    BlendMode, CanvasId, Crop, ItemId, ItemTransform, Rational, Rgba8, SceneId, SourceId,
    VariableId,
};
use estream_project::{
    AudioConfig, Canvas, FilterDef, ItemContent, Project, ProjectAudio, Scene, SceneItem,
    SourceDef, Transition, VarValue, Variable,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Error)]
pub enum CommandError {
    #[error("canvas {0:?} does not exist")]
    NoCanvas(CanvasId),
    #[error("scene {0:?} does not exist")]
    NoScene(SceneId),
    #[error("source {0:?} does not exist")]
    NoSource(SourceId),
    #[error("item {0:?} does not exist")]
    NoItem(ItemId),
    #[error("an object with id {0} already exists")]
    DuplicateId(String),
    #[error("item {0:?} is not a group")]
    NotAGroup(ItemId),
    #[error("cannot move a group into itself or its descendants")]
    Cycle,
    #[error("scene {scene:?} belongs to a different canvas than {canvas:?}")]
    WrongCanvas { scene: SceneId, canvas: CanvasId },
    #[error("invalid value: {0}")]
    Invalid(String),
}

/// Partial update of a scene item. `None` fields are left unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<ItemTransform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<BlendMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<estream_project::ItemFill>,
    /// `Some(None)` removes the mask (written as `null`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub mask: Option<Option<estream_project::ItemMask>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animations: Option<estream_project::ItemAnimations>,
}

/// A field that is present (even as `null`) is `Some`, so `null` can clear a value.
fn present<'de, T, D>(d: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    T::deserialize(d).map(Some)
}

impl ItemPatch {
    /// Bitmask of the fields this patch touches (used for undo coalescing).
    pub fn fields(&self) -> u16 {
        [
            self.name.is_some(),
            self.transform.is_some(),
            self.crop.is_some(),
            self.visible.is_some(),
            self.locked.is_some(),
            self.opacity.is_some(),
            self.blend.is_some(),
            self.fill.is_some(),
            self.mask.is_some(),
            self.animations.is_some(),
        ]
        .iter()
        .enumerate()
        .fold(0, |mask, (i, set)| mask | ((*set as u16) << i))
    }
}

/// Partial update of a canvas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<Rational>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgba8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_scenes: Option<bool>,
    /// A gradient background, or a solid one (which clears the gradient). Also sets
    /// `Canvas::background` to the solid color or first stop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_paint: Option<estream_core::Paint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    AddCanvas {
        canvas: Canvas,
        index: usize,
    },
    /// Removes a canvas and all of its scenes.
    RemoveCanvas {
        canvas: CanvasId,
    },
    UpdateCanvas {
        canvas: CanvasId,
        patch: CanvasPatch,
    },
    AddScene {
        scene: Scene,
        index: usize,
    },
    RemoveScene {
        scene: SceneId,
    },
    RenameScene {
        scene: SceneId,
        name: String,
    },
    MoveScene {
        scene: SceneId,
        index: usize,
    },
    SetActiveScene {
        canvas: CanvasId,
        scene: Option<SceneId>,
    },
    AddSource {
        source: SourceDef,
        index: usize,
    },
    /// Removes a source and every item that references it.
    RemoveSource {
        source: SourceId,
    },
    RenameSource {
        source: SourceId,
        name: String,
    },
    SetSourceSettings {
        source: SourceId,
        settings: serde_json::Value,
    },
    /// Replaces a source's mixer settings (volume, mute, tracks, filters…).
    UpdateSourceAudio {
        source: SourceId,
        audio: AudioConfig,
    },
    /// Replaces a source's video filter chain.
    SetSourceFilters {
        source: SourceId,
        filters: Vec<FilterDef>,
    },
    /// Records a source to a file of its own with every recording, or not.
    SetSourceRecord {
        source: SourceId,
        record: bool,
    },
    /// Replaces project-wide audio settings (monitoring device).
    SetProjectAudio {
        audio: ProjectAudio,
    },
    /// Replaces the program transition (custom shaders are validated by the engine first).
    SetTransition {
        transition: Transition,
    },
    /// Replaces the collection's macros and triggers.
    SetAutomation {
        automation: estream_project::Automation,
    },
    /// Replaces the soundboard (pads and pages).
    SetSoundboard {
        soundboard: estream_project::Soundboard,
    },
    /// Sets the values of variables together (one Apply in the Variables panel).
    SetVariables {
        set: Vec<(VariableId, VarValue)>,
    },
    /// Adds a variable at `index` in the panel.
    AddVariable {
        variable: Variable,
        index: usize,
    },
    /// Removes a variable; settings bound to it go back to their own values.
    RemoveVariable {
        variable: VariableId,
    },
    /// Replaces a variable's name, value, options, file filter and sharing.
    UpdateVariable {
        variable: Variable,
    },
    /// Moves a variable to `index` in the panel.
    MoveVariable {
        variable: VariableId,
        index: usize,
    },
    /// Binds a source setting to a variable, or unbinds it (`None`).
    BindSetting {
        source: SourceId,
        key: String,
        variable: Option<VariableId>,
    },
    AddItem {
        scene: SceneId,
        parent: Option<ItemId>,
        index: usize,
        item: SceneItem,
    },
    RemoveItem {
        scene: SceneId,
        item: ItemId,
    },
    MoveItem {
        scene: SceneId,
        item: ItemId,
        parent: Option<ItemId>,
        index: usize,
    },
    UpdateItem {
        scene: SceneId,
        item: ItemId,
        patch: ItemPatch,
    },
    /// Applies all commands or none (a transaction).
    Batch {
        commands: Vec<Command>,
    },
}

/// What changed, for UI and remote API consumers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Change {
    /// The program transition settings changed.
    TransitionChanged,
    /// Macros or triggers changed.
    AutomationChanged,
    /// Soundboard pads or pages changed.
    SoundboardChanged,
    /// Variables were added, removed or changed; `values` when only their values changed.
    VariablesChanged {
        ids: Vec<VariableId>,
        #[serde(default)]
        values: bool,
    },
    CanvasAdded {
        canvas: CanvasId,
    },
    CanvasRemoved {
        canvas: CanvasId,
    },
    CanvasChanged {
        canvas: CanvasId,
    },
    SceneAdded {
        scene: SceneId,
    },
    SceneRemoved {
        scene: SceneId,
    },
    SceneChanged {
        scene: SceneId,
    },
    ActiveSceneChanged {
        canvas: CanvasId,
        scene: Option<SceneId>,
    },
    SourceAdded {
        source: SourceId,
    },
    SourceRemoved {
        source: SourceId,
    },
    SourceChanged {
        source: SourceId,
    },
    ItemAdded {
        scene: SceneId,
        item: ItemId,
    },
    ItemRemoved {
        scene: SceneId,
        item: ItemId,
    },
    ItemMoved {
        scene: SceneId,
        item: ItemId,
    },
    ItemChanged {
        scene: SceneId,
        item: ItemId,
    },
}

/// Identifies edits that merge into one undo step when repeated quickly (e.g. drags).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CoalesceKey {
    Item(ItemId, u16),
    Canvas(CanvasId),
    SourceSettings(SourceId),
    SourceAudio(SourceId),
    SourceFilters(SourceId),
    Automation,
    Soundboard,
}

#[derive(Debug)]
pub struct Applied {
    /// Command that exactly reverts this application.
    pub inverse: Command,
    pub changes: Vec<Change>,
}

fn insert_index(index: usize, len: usize) -> usize {
    index.min(len)
}

impl Command {
    /// Sets the variable named `name` to `value` (read as the variable's type: `"3"` sets a
    /// number, lines set a list). Says why when there's no such variable or it doesn't fit.
    pub fn set_variable(
        project: &Project,
        name: &str,
        value: &serde_json::Value,
    ) -> Result<Command, String> {
        let name = name.trim();
        if estream_project::variables::is_channel(name) {
            return Err(format!(
                "“{name}” is a channel variable: Clutch keeps it up to date, so it can't be set"
            ));
        }
        let var = estream_project::variables::named(&project.variables, name)
            .ok_or_else(|| format!("there's no variable “{name}”"))?;
        let kind = var.kind();
        let value = VarValue::from_json(kind, value)
            .filter(|v| var.accepts(v))
            .ok_or_else(|| match kind {
                estream_project::VarKind::Choice => {
                    format!("“{name}” takes one of: {}", var.options.join(", "))
                }
                _ => format!("“{name}” takes {}", article(kind.label())),
            })?;
        Ok(Command::SetVariables {
            set: vec![(var.id, value)],
        })
    }

    /// Deletes a scene and the sources only it uses, as one step: left behind, they would keep
    /// running (a browser page, a camera) with nothing in the studio showing them.
    pub fn delete_scene(project: &Project, scene: SceneId) -> Command {
        Self::with_sources_of(project, &[scene], Command::RemoveScene { scene })
    }

    /// Deletes a canvas with its scenes and the sources only they use, as one step.
    pub fn delete_canvas(project: &Project, canvas: CanvasId) -> Command {
        let scenes: Vec<SceneId> = project.scenes_of(canvas).map(|s| s.id).collect();
        Self::with_sources_of(project, &scenes, Command::RemoveCanvas { canvas })
    }

    /// `remove` (which takes `scenes` out), then the sources no other scene uses. Sources
    /// heard in every scene stay.
    fn with_sources_of(project: &Project, scenes: &[SceneId], remove: Command) -> Command {
        let mut commands = vec![remove];
        commands.extend(
            project
                .sources
                .iter()
                .filter(|s| !s.audio.global)
                .filter(|s| {
                    let uses = project.items_using(s.id);
                    !uses.is_empty() && uses.iter().all(|(scene, _)| scenes.contains(scene))
                })
                .map(|s| Command::RemoveSource { source: s.id }),
        );
        Command::Batch { commands }
    }
}

fn article(label: &str) -> String {
    let l = label.to_lowercase();
    match l.as_str() {
        "on/off" => "on or off".into(),
        "text" => "text".into(),
        _ => format!("a {l}"),
    }
}

impl Command {
    pub fn coalesce_key(&self) -> Option<CoalesceKey> {
        match self {
            Command::UpdateItem { item, patch, .. } => {
                Some(CoalesceKey::Item(*item, patch.fields()))
            }
            Command::UpdateCanvas { canvas, .. } => Some(CoalesceKey::Canvas(*canvas)),
            Command::SetSourceSettings { source, .. } => Some(CoalesceKey::SourceSettings(*source)),
            Command::UpdateSourceAudio { source, .. } => Some(CoalesceKey::SourceAudio(*source)),
            Command::SetSourceFilters { source, .. } => Some(CoalesceKey::SourceFilters(*source)),
            Command::SetAutomation { .. } => Some(CoalesceKey::Automation),
            Command::SetSoundboard { .. } => Some(CoalesceKey::Soundboard),
            _ => None,
        }
    }

    /// Applies the command. On error the project is left unchanged.
    pub fn apply(self, project: &mut Project) -> Result<Applied, CommandError> {
        use Command::*;
        match self {
            AddCanvas { canvas, index } => {
                if project.canvas(canvas.id).is_some() {
                    return Err(CommandError::DuplicateId(canvas.id.to_string()));
                }
                validate_canvas(canvas.width, canvas.height, canvas.fps)?;
                if canvas.active_scene.is_some() {
                    return Err(CommandError::Invalid(
                        "new canvas cannot have an active scene".into(),
                    ));
                }
                let id = canvas.id;
                let index = insert_index(index, project.canvases.len());
                project.canvases.insert(index, canvas);
                Ok(applied(
                    RemoveCanvas { canvas: id },
                    Change::CanvasAdded { canvas: id },
                ))
            }
            RemoveCanvas { canvas } => {
                let index = project
                    .canvases
                    .iter()
                    .position(|c| c.id == canvas)
                    .ok_or(CommandError::NoCanvas(canvas))?;
                let mut cascade: Vec<Command> = Vec::new();
                if project.canvases[index].active_scene.is_some() {
                    cascade.push(SetActiveScene {
                        canvas,
                        scene: None,
                    });
                }
                cascade.extend(
                    project
                        .scenes_of(canvas)
                        .map(|s| RemoveScene { scene: s.id }),
                );
                if !cascade.is_empty() {
                    cascade.push(RemoveCanvas { canvas });
                    return Batch { commands: cascade }.apply(project);
                }
                let removed = project.canvases.remove(index);
                Ok(applied(
                    AddCanvas {
                        canvas: removed,
                        index,
                    },
                    Change::CanvasRemoved { canvas },
                ))
            }
            UpdateCanvas { canvas, patch } => {
                let c = project
                    .canvas_mut(canvas)
                    .ok_or(CommandError::NoCanvas(canvas))?;
                validate_canvas(
                    patch.width.unwrap_or(c.width),
                    patch.height.unwrap_or(c.height),
                    patch.fps.unwrap_or(c.fps),
                )?;
                let mut old = CanvasPatch::default();
                if let Some(v) = patch.name {
                    old.name = Some(std::mem::replace(&mut c.name, v));
                }
                if let Some(v) = patch.width {
                    old.width = Some(std::mem::replace(&mut c.width, v));
                }
                if let Some(v) = patch.height {
                    old.height = Some(std::mem::replace(&mut c.height, v));
                }
                if let Some(v) = patch.fps {
                    old.fps = Some(std::mem::replace(&mut c.fps, v));
                }
                if let Some(v) = patch.background {
                    old.background = Some(std::mem::replace(&mut c.background, v));
                }
                if let Some(v) = patch.follow_scenes {
                    old.follow_scenes = Some(std::mem::replace(&mut c.follow_scenes, v));
                }
                if let Some(p) = patch.background_paint {
                    let p = p.normalized();
                    old.background_paint = Some(
                        c.background_paint
                            .clone()
                            .unwrap_or(estream_core::Paint::solid(c.background)),
                    );
                    old.background.get_or_insert(c.background);
                    c.background = p.first_color();
                    c.background_paint = p.is_gradient().then_some(p);
                }
                Ok(applied(
                    UpdateCanvas { canvas, patch: old },
                    Change::CanvasChanged { canvas },
                ))
            }
            AddScene { scene, index } => {
                if project.scene(scene.id).is_some() {
                    return Err(CommandError::DuplicateId(scene.id.to_string()));
                }
                if project.canvas(scene.canvas).is_none() {
                    return Err(CommandError::NoCanvas(scene.canvas));
                }
                validate_items(project, &scene.items, &mut Vec::new())?;
                let id = scene.id;
                let index = insert_index(index, project.scenes.len());
                project.scenes.insert(index, scene);
                Ok(applied(
                    RemoveScene { scene: id },
                    Change::SceneAdded { scene: id },
                ))
            }
            RemoveScene { scene } => {
                let index = project
                    .scenes
                    .iter()
                    .position(|s| s.id == scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let canvas = project.scenes[index].canvas;
                let is_active = project
                    .canvas(canvas)
                    .is_some_and(|c| c.active_scene == Some(scene));
                if is_active {
                    // Fall back to a neighbouring scene of the same canvas.
                    let fallback = project
                        .scenes_of(canvas)
                        .map(|s| s.id)
                        .find(|id| *id != scene);
                    return Batch {
                        commands: vec![
                            SetActiveScene {
                                canvas,
                                scene: fallback,
                            },
                            RemoveScene { scene },
                        ],
                    }
                    .apply(project);
                }
                let removed = project.scenes.remove(index);
                Ok(applied(
                    AddScene {
                        scene: removed,
                        index,
                    },
                    Change::SceneRemoved { scene },
                ))
            }
            RenameScene { scene, name } => {
                let s = project
                    .scene_mut(scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let old = std::mem::replace(&mut s.name, name);
                Ok(applied(
                    RenameScene { scene, name: old },
                    Change::SceneChanged { scene },
                ))
            }
            MoveScene { scene, index } => {
                let from = project
                    .scenes
                    .iter()
                    .position(|s| s.id == scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let s = project.scenes.remove(from);
                let to = insert_index(index, project.scenes.len());
                project.scenes.insert(to, s);
                Ok(applied(
                    MoveScene { scene, index: from },
                    Change::SceneChanged { scene },
                ))
            }
            SetActiveScene { canvas, scene } => {
                if let Some(sid) = scene {
                    let s = project.scene(sid).ok_or(CommandError::NoScene(sid))?;
                    if s.canvas != canvas {
                        return Err(CommandError::WrongCanvas { scene: sid, canvas });
                    }
                }
                let c = project
                    .canvas_mut(canvas)
                    .ok_or(CommandError::NoCanvas(canvas))?;
                let old = std::mem::replace(&mut c.active_scene, scene);
                Ok(applied(
                    SetActiveScene { canvas, scene: old },
                    Change::ActiveSceneChanged { canvas, scene },
                ))
            }
            AddSource { source, index } => {
                if project.source(source.id).is_some() {
                    return Err(CommandError::DuplicateId(source.id.to_string()));
                }
                if source.kind.trim().is_empty() {
                    return Err(CommandError::Invalid(
                        "source kind must not be empty".into(),
                    ));
                }
                let id = source.id;
                let index = insert_index(index, project.sources.len());
                project.sources.insert(index, source);
                Ok(applied(
                    RemoveSource { source: id },
                    Change::SourceAdded { source: id },
                ))
            }
            RemoveSource { source } => {
                let index = project
                    .sources
                    .iter()
                    .position(|s| s.id == source)
                    .ok_or(CommandError::NoSource(source))?;
                let users = project.items_using(source);
                if !users.is_empty() {
                    let mut commands: Vec<Command> = users
                        .into_iter()
                        .rev() // children before parents, later items first: indices stay valid
                        .map(|(scene, item)| RemoveItem { scene, item })
                        .collect();
                    commands.push(RemoveSource { source });
                    return Batch { commands }.apply(project);
                }
                let removed = project.sources.remove(index);
                Ok(applied(
                    AddSource {
                        source: removed,
                        index,
                    },
                    Change::SourceRemoved { source },
                ))
            }
            RenameSource { source, name } => {
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = std::mem::replace(&mut s.name, name);
                Ok(applied(
                    RenameSource { source, name: old },
                    Change::SourceChanged { source },
                ))
            }
            SetSourceSettings { source, settings } => {
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = std::mem::replace(&mut s.settings, settings);
                Ok(applied(
                    SetSourceSettings {
                        source,
                        settings: old,
                    },
                    Change::SourceChanged { source },
                ))
            }
            UpdateSourceAudio { source, audio } => {
                if !(-100.0..=26.0).contains(&audio.volume_db)
                    || !(0.0..=1.0).contains(&audio.balance)
                {
                    return Err(CommandError::Invalid(
                        "volume or balance out of range".into(),
                    ));
                }
                if audio.sync_offset_ms > 2000 {
                    return Err(CommandError::Invalid(
                        "sync offset must be at most 2000 ms".into(),
                    ));
                }
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = std::mem::replace(&mut s.audio, audio);
                Ok(applied(
                    UpdateSourceAudio { source, audio: old },
                    Change::SourceChanged { source },
                ))
            }
            SetSourceFilters { source, filters } => {
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = std::mem::replace(&mut s.filters, filters);
                Ok(applied(
                    SetSourceFilters {
                        source,
                        filters: old,
                    },
                    Change::SourceChanged { source },
                ))
            }
            SetSourceRecord { source, record } => {
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = std::mem::replace(&mut s.record, record);
                Ok(applied(
                    SetSourceRecord {
                        source,
                        record: old,
                    },
                    Change::SourceChanged { source },
                ))
            }
            SetTransition { transition } => {
                let old = std::mem::replace(&mut project.transition, transition);
                Ok(Applied {
                    inverse: SetTransition { transition: old },
                    changes: vec![Change::TransitionChanged],
                })
            }
            SetAutomation { automation } => {
                let old = std::mem::replace(&mut project.automation, automation);
                Ok(Applied {
                    inverse: SetAutomation { automation: old },
                    changes: vec![Change::AutomationChanged],
                })
            }
            SetSoundboard { soundboard } => {
                let old = std::mem::replace(&mut project.soundboard, soundboard);
                Ok(Applied {
                    inverse: SetSoundboard { soundboard: old },
                    changes: vec![Change::SoundboardChanged],
                })
            }
            SetVariables { set } => {
                let mut old = Vec::with_capacity(set.len());
                for (id, value) in &set {
                    let v = project
                        .variables
                        .iter()
                        .find(|v| v.id == *id)
                        .ok_or_else(|| CommandError::Invalid(format!("no variable {id}")))?;
                    if !v.accepts(value) {
                        return Err(CommandError::Invalid(format!(
                            "\"{}\" takes {}",
                            v.name,
                            v.kind().label().to_lowercase()
                        )));
                    }
                    old.push((*id, v.value.clone()));
                }
                let ids: Vec<VariableId> = set.iter().map(|(id, _)| *id).collect();
                for (id, value) in set {
                    if let Some(v) = project.variables.iter_mut().find(|v| v.id == id) {
                        v.value = value;
                    }
                }
                old.reverse();
                Ok(Applied {
                    inverse: SetVariables { set: old },
                    changes: vec![Change::VariablesChanged { ids, values: true }],
                })
            }
            AddVariable { variable, index } => {
                check_variable(project, &variable)?;
                if project.variables.iter().any(|v| v.id == variable.id) {
                    return Err(CommandError::DuplicateId(variable.id.to_string()));
                }
                let id = variable.id;
                let index = insert_index(index, project.variables.len());
                project.variables.insert(index, variable);
                Ok(Applied {
                    inverse: RemoveVariable { variable: id },
                    changes: vec![Change::VariablesChanged {
                        ids: vec![id],
                        values: false,
                    }],
                })
            }
            RemoveVariable { variable } => {
                let index = project
                    .variables
                    .iter()
                    .position(|v| v.id == variable)
                    .ok_or_else(|| CommandError::Invalid(format!("no variable {variable}")))?;
                let removed = project.variables.remove(index);
                let mut restore = vec![AddVariable {
                    variable: removed,
                    index,
                }];
                let mut changes = vec![Change::VariablesChanged {
                    ids: vec![variable],
                    values: false,
                }];
                for s in &mut project.sources {
                    let before = restore.len();
                    let keys: Vec<String> = s
                        .bindings
                        .iter()
                        .filter(|(_, v)| **v == variable)
                        .map(|(k, _)| k.clone())
                        .collect();
                    for key in keys {
                        s.bindings.remove(&key);
                        restore.push(BindSetting {
                            source: s.id,
                            key,
                            variable: Some(variable),
                        });
                    }
                    if restore.len() > before {
                        changes.push(Change::SourceChanged { source: s.id });
                    }
                }
                Ok(Applied {
                    inverse: Batch { commands: restore },
                    changes,
                })
            }
            UpdateVariable { variable } => {
                check_variable(project, &variable)?;
                if !variable.accepts(&variable.value) {
                    return Err(CommandError::Invalid(format!(
                        "\"{}\" isn't one of its options",
                        variable.name
                    )));
                }
                let id = variable.id;
                let v = project
                    .variables
                    .iter_mut()
                    .find(|v| v.id == id)
                    .ok_or_else(|| CommandError::Invalid(format!("no variable {id}")))?;
                let old = std::mem::replace(v, variable);
                Ok(Applied {
                    inverse: UpdateVariable { variable: old },
                    changes: vec![Change::VariablesChanged {
                        ids: vec![id],
                        values: false,
                    }],
                })
            }
            MoveVariable { variable, index } => {
                let from = project
                    .variables
                    .iter()
                    .position(|v| v.id == variable)
                    .ok_or_else(|| CommandError::Invalid(format!("no variable {variable}")))?;
                let v = project.variables.remove(from);
                let index = insert_index(index, project.variables.len());
                project.variables.insert(index, v);
                Ok(Applied {
                    inverse: MoveVariable {
                        variable,
                        index: from,
                    },
                    changes: vec![Change::VariablesChanged {
                        ids: vec![variable],
                        values: false,
                    }],
                })
            }
            BindSetting {
                source,
                key,
                variable,
            } => {
                if let Some(id) = variable
                    && !project.variables.iter().any(|v| v.id == id)
                {
                    return Err(CommandError::Invalid(format!("no variable {id}")));
                }
                if key.is_empty() {
                    return Err(CommandError::Invalid("a binding needs a setting".into()));
                }
                let s = project
                    .source_mut(source)
                    .ok_or(CommandError::NoSource(source))?;
                let old = match variable {
                    Some(id) => s.bindings.insert(key.clone(), id),
                    None => s.bindings.remove(&key),
                };
                Ok(applied(
                    BindSetting {
                        source,
                        key,
                        variable: old,
                    },
                    Change::SourceChanged { source },
                ))
            }
            SetProjectAudio { audio } => {
                let old = std::mem::replace(&mut project.audio, audio);
                Ok(Applied {
                    inverse: SetProjectAudio { audio: old },
                    changes: Vec::new(),
                })
            }
            AddItem {
                scene,
                parent,
                index,
                item,
            } => {
                let mut ids = Vec::new();
                validate_items(project, std::slice::from_ref(&item), &mut ids)?;
                let s = project
                    .scene_mut(scene)
                    .ok_or(CommandError::NoScene(scene))?;
                if let Some(dup) = ids.iter().find(|id| s.find_item(**id).is_some()) {
                    return Err(CommandError::DuplicateId(dup.to_string()));
                }
                let siblings = match parent {
                    Some(pid) => {
                        s.find_item(pid).ok_or(CommandError::NoItem(pid))?;
                        s.children_mut(Some(pid))
                            .ok_or(CommandError::NotAGroup(pid))?
                    }
                    None => &mut s.items,
                };
                let id = item.id;
                let index = insert_index(index, siblings.len());
                siblings.insert(index, item);
                Ok(applied(
                    RemoveItem { scene, item: id },
                    Change::ItemAdded { scene, item: id },
                ))
            }
            RemoveItem { scene, item } => {
                let s = project
                    .scene_mut(scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let (parent, index) = s.locate_item(item).ok_or(CommandError::NoItem(item))?;
                let removed = s
                    .children_mut(parent)
                    .ok_or(CommandError::NoItem(item))?
                    .remove(index);
                Ok(applied(
                    AddItem {
                        scene,
                        parent,
                        index,
                        item: removed,
                    },
                    Change::ItemRemoved { scene, item },
                ))
            }
            MoveItem {
                scene,
                item,
                parent,
                index,
            } => {
                let s = project
                    .scene_mut(scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let (old_parent, old_index) =
                    s.locate_item(item).ok_or(CommandError::NoItem(item))?;
                if let Some(pid) = parent {
                    let target = s.find_item(pid).ok_or(CommandError::NoItem(pid))?;
                    if !target.is_group() {
                        return Err(CommandError::NotAGroup(pid));
                    }
                    if s.find_item(item).is_some_and(|i| i.contains(pid)) {
                        return Err(CommandError::Cycle);
                    }
                }
                let moved = s
                    .children_mut(old_parent)
                    .ok_or(CommandError::NoItem(item))?
                    .remove(old_index);
                let siblings = s.children_mut(parent).ok_or(CommandError::NoItem(item))?;
                let to = insert_index(index, siblings.len());
                siblings.insert(to, moved);
                Ok(applied(
                    MoveItem {
                        scene,
                        item,
                        parent: old_parent,
                        index: old_index,
                    },
                    Change::ItemMoved { scene, item },
                ))
            }
            UpdateItem { scene, item, patch } => {
                if let Some(o) = patch.opacity
                    && !(0.0..=1.0).contains(&o)
                {
                    return Err(CommandError::Invalid(format!(
                        "opacity {o} is outside 0..=1"
                    )));
                }
                let s = project
                    .scene_mut(scene)
                    .ok_or(CommandError::NoScene(scene))?;
                let it = s.find_item_mut(item).ok_or(CommandError::NoItem(item))?;
                if let Some(Some(mask)) = &patch.mask {
                    if it.source_id().is_none() {
                        return Err(CommandError::Invalid("groups can't have masks".into()));
                    }
                    mask.validate().map_err(CommandError::Invalid)?;
                }
                if let Some(animations) = &patch.animations {
                    if it.source_id().is_none() {
                        return Err(CommandError::Invalid(
                            "groups can't have show or hide animations".into(),
                        ));
                    }
                    animations.validate().map_err(CommandError::Invalid)?;
                }
                let mut old = ItemPatch::default();
                if let Some(v) = patch.name {
                    old.name = Some(std::mem::replace(&mut it.name, v));
                }
                if let Some(v) = patch.transform {
                    old.transform = Some(std::mem::replace(&mut it.transform, v));
                }
                if let Some(v) = patch.crop {
                    old.crop = Some(std::mem::replace(&mut it.crop, v));
                }
                if let Some(v) = patch.visible {
                    old.visible = Some(std::mem::replace(&mut it.visible, v));
                }
                if let Some(v) = patch.locked {
                    old.locked = Some(std::mem::replace(&mut it.locked, v));
                }
                if let Some(v) = patch.opacity {
                    old.opacity = Some(std::mem::replace(&mut it.opacity, v));
                }
                if let Some(v) = patch.blend {
                    old.blend = Some(std::mem::replace(&mut it.blend, v));
                }
                if let Some(v) = patch.fill {
                    old.fill = Some(std::mem::replace(&mut it.fill, v));
                }
                if let Some(v) = patch.mask {
                    old.mask = Some(std::mem::replace(&mut it.mask, v));
                }
                if let Some(v) = patch.animations {
                    old.animations = Some(std::mem::replace(&mut it.animations, v));
                }
                Ok(applied(
                    UpdateItem {
                        scene,
                        item,
                        patch: old,
                    },
                    Change::ItemChanged { scene, item },
                ))
            }
            Batch { commands } => {
                let mut inverses = Vec::with_capacity(commands.len());
                let mut changes = Vec::new();
                for command in commands {
                    match command.apply(project) {
                        Ok(a) => {
                            inverses.push(a.inverse);
                            changes.extend(a.changes);
                        }
                        Err(err) => {
                            // Roll back everything applied so far, newest first.
                            for inverse in inverses.into_iter().rev() {
                                if let Err(e) = inverse.apply(project) {
                                    tracing::error!(error = %e, "rollback failed; project may be inconsistent");
                                }
                            }
                            return Err(err);
                        }
                    }
                }
                inverses.reverse();
                Ok(Applied {
                    inverse: Batch { commands: inverses },
                    changes,
                })
            }
        }
    }
}

/// A variable's name is valid and no other variable has it.
fn check_variable(project: &Project, variable: &Variable) -> Result<(), CommandError> {
    estream_project::variables::check_name(&variable.name).map_err(CommandError::Invalid)?;
    if project
        .variables
        .iter()
        .any(|v| v.id != variable.id && v.name == variable.name)
    {
        return Err(CommandError::Invalid(format!(
            "there is already a variable \"{}\"",
            variable.name
        )));
    }
    Ok(())
}

fn applied(inverse: Command, change: Change) -> Applied {
    Applied {
        inverse,
        changes: vec![change],
    }
}

fn validate_canvas(width: u32, height: u32, fps: Rational) -> Result<(), CommandError> {
    if !(16..=16384).contains(&width) || !(16..=16384).contains(&height) {
        return Err(CommandError::Invalid(format!(
            "canvas size {width}x{height} is outside 16..=16384"
        )));
    }
    if !fps.is_valid() || fps.as_f64() > 1000.0 {
        return Err(CommandError::Invalid(format!(
            "frame rate {}/{} is invalid",
            fps.num, fps.den
        )));
    }
    Ok(())
}

/// Checks that items reference existing sources and have unique IDs; collects their IDs.
fn validate_items(
    project: &Project,
    items: &[SceneItem],
    ids: &mut Vec<ItemId>,
) -> Result<(), CommandError> {
    for item in items {
        if ids.contains(&item.id) {
            return Err(CommandError::DuplicateId(item.id.to_string()));
        }
        ids.push(item.id);
        if !(0.0..=1.0).contains(&item.opacity) {
            return Err(CommandError::Invalid(format!(
                "opacity {} is outside 0..=1",
                item.opacity
            )));
        }
        match &item.content {
            ItemContent::Source { source } => {
                project
                    .source(*source)
                    .ok_or(CommandError::NoSource(*source))?;
            }
            ItemContent::Group { items } => validate_items(project, items, ids)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::SourceDef;
    use glam::Vec2;

    fn project() -> (Project, SceneId) {
        let p = Project::new_default(1920, 1080, Rational::fps(60));
        let scene = p.scenes[0].id;
        (p, scene)
    }

    fn add_source(p: &mut Project) -> SourceId {
        let src = SourceDef::new("Cam", "color", serde_json::json!({}));
        let id = src.id;
        Command::AddSource {
            source: src,
            index: usize::MAX,
        }
        .apply(p)
        .unwrap();
        id
    }

    #[test]
    fn variables_set_bind_remove_and_undo() {
        use estream_project::{VarValue, Variable};
        let (mut p, _) = project();
        let src = add_source(&mut p);
        let game = Variable::new("game", VarValue::Text("PUBG".into()));
        let id = game.id;
        let add = Command::AddVariable {
            variable: game.clone(),
            index: usize::MAX,
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(
            add.changes,
            vec![Change::VariablesChanged {
                ids: vec![id],
                values: false,
            }]
        );
        // Names are unique and checked.
        let dup = Variable::new("game", VarValue::Text(String::new()));
        assert!(
            Command::AddVariable {
                variable: dup,
                index: 0
            }
            .apply(&mut p)
            .is_err()
        );
        let bad = Variable::new("uptime", VarValue::Text(String::new()));
        assert!(
            Command::AddVariable {
                variable: bad,
                index: 0
            }
            .apply(&mut p)
            .is_err()
        );

        // Values must fit the type.
        let wrong = Command::SetVariables {
            set: vec![(id, VarValue::Number(1.0))],
        };
        assert!(wrong.apply(&mut p).is_err());
        let set = Command::SetVariables {
            set: vec![(id, VarValue::Text("Apex".into()))],
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.variables[0].value, VarValue::Text("Apex".into()));

        Command::BindSetting {
            source: src,
            key: "text".into(),
            variable: Some(id),
        }
        .apply(&mut p)
        .unwrap();
        // Removing the variable unbinds; undo brings both back.
        let rm = Command::RemoveVariable { variable: id }
            .apply(&mut p)
            .unwrap();
        assert!(p.variables.is_empty());
        assert!(p.source(src).unwrap().bindings.is_empty());
        assert!(rm.changes.contains(&Change::SourceChanged { source: src }));
        rm.inverse.apply(&mut p).unwrap();
        assert_eq!(p.source(src).unwrap().bindings["text"], id);
        set.inverse.apply(&mut p).unwrap();
        assert_eq!(p.variables[0].value, VarValue::Text("PUBG".into()));

        // Moving and updating.
        let brb = Variable::new("brb", VarValue::Toggle(false));
        Command::AddVariable {
            variable: brb.clone(),
            index: 0,
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.variables[0].name, "brb");
        let mv = Command::MoveVariable {
            variable: brb.id,
            index: 1,
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.variables[1].name, "brb");
        mv.inverse.apply(&mut p).unwrap();
        assert_eq!(p.variables[0].name, "brb");
        let mut renamed = brb.clone();
        renamed.name = "game".into();
        assert!(
            Command::UpdateVariable {
                variable: renamed.clone()
            }
            .apply(&mut p)
            .is_err()
        );
        renamed.name = "break".into();
        let up = Command::UpdateVariable { variable: renamed }
            .apply(&mut p)
            .unwrap();
        assert_eq!(p.variables[0].name, "break");
        up.inverse.apply(&mut p).unwrap();
        assert_eq!(p.variables[0], brb);
    }

    #[test]
    fn invalid_reference_is_rejected_without_changes() {
        let (mut p, scene) = project();
        let before = p.clone();
        let err = Command::AddItem {
            scene,
            parent: None,
            index: 0,
            item: SceneItem::source(SourceId::new()),
        }
        .apply(&mut p)
        .unwrap_err();
        assert!(matches!(err, CommandError::NoSource(_)));
        assert_eq!(p, before);
    }

    #[test]
    fn failed_batch_rolls_back() {
        let (mut p, scene) = project();
        let src = add_source(&mut p);
        let before = p.clone();
        let item = SceneItem::source(src);
        let err = Command::Batch {
            commands: vec![
                Command::RenameScene {
                    scene,
                    name: "Renamed".into(),
                },
                Command::AddItem {
                    scene,
                    parent: None,
                    index: 0,
                    item,
                },
                Command::RemoveScene {
                    scene: SceneId::new(),
                },
            ],
        }
        .apply(&mut p)
        .unwrap_err();
        assert!(matches!(err, CommandError::NoScene(_)));
        assert_eq!(p, before);
    }

    #[test]
    fn remove_shared_source_and_restore_with_original_ids() {
        let (mut p, scene_a) = project();
        let canvas = p.canvases[0].id;
        let scene_b = Scene::new("B", canvas);
        let scene_b_id = scene_b.id;
        Command::AddScene {
            scene: scene_b,
            index: 1,
        }
        .apply(&mut p)
        .unwrap();
        let src = add_source(&mut p);
        let other = add_source(&mut p);
        for scene in [scene_a, scene_b_id] {
            for s in [other, src, other] {
                Command::AddItem {
                    scene,
                    parent: None,
                    index: usize::MAX,
                    item: SceneItem::source(s),
                }
                .apply(&mut p)
                .unwrap();
            }
        }
        // Also nest a use inside a group.
        let group = SceneItem::group("G", vec![SceneItem::source(other), SceneItem::source(src)]);
        Command::AddItem {
            scene: scene_a,
            parent: None,
            index: 1,
            item: group,
        }
        .apply(&mut p)
        .unwrap();
        let before = p.clone();

        let applied = Command::RemoveSource { source: src }.apply(&mut p).unwrap();
        assert!(p.source(src).is_none());
        assert!(p.items_using(src).is_empty());
        assert_eq!(p.items_using(other).len(), 5);

        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before, "source, items, ids and order fully restored");
    }

    #[test]
    fn deleting_a_scene_or_canvas_takes_the_sources_only_it_uses() {
        let (mut p, scene_a) = project();
        let canvas = p.canvases[0].id;
        let scene_b = Scene::new("B", canvas);
        let b = scene_b.id;
        Command::AddScene {
            scene: scene_b,
            index: 1,
        }
        .apply(&mut p)
        .unwrap();
        let [only_a, shared, global, unplaced] = [0; 4].map(|_| add_source(&mut p));
        p.sources
            .iter_mut()
            .find(|s| s.id == global)
            .unwrap()
            .audio
            .global = true;
        for (scene, source) in [
            (scene_a, only_a),
            (scene_a, shared),
            (scene_a, global),
            (b, shared),
        ] {
            Command::AddItem {
                scene,
                parent: None,
                index: usize::MAX,
                item: SceneItem::group("G", vec![SceneItem::source(source)]),
            }
            .apply(&mut p)
            .unwrap();
        }
        let before = p.clone();
        let left = |p: &Project| p.sources.iter().map(|s| s.id).collect::<Vec<_>>();

        let applied = Command::delete_scene(&p, scene_a).apply(&mut p).unwrap();
        assert_eq!(left(&p), [shared, global, unplaced]);
        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before, "one undo brings the scene and its sources back");

        let applied = Command::delete_canvas(&p, canvas).apply(&mut p).unwrap();
        assert_eq!(left(&p), [global, unplaced]);
        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn item_fill_applies_and_undoes() {
        let (mut p, scene) = project();
        let src = add_source(&mut p);
        let item = SceneItem::source(src);
        let id = item.id;
        Command::AddItem {
            scene,
            parent: None,
            index: 0,
            item,
        }
        .apply(&mut p)
        .unwrap();
        let before = p.clone();
        let applied = Command::UpdateItem {
            scene,
            item: id,
            patch: ItemPatch {
                fill: Some(estream_project::ItemFill::FROSTED),
                ..Default::default()
            },
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(
            p.scenes[0].find_item(id).unwrap().fill,
            estream_project::ItemFill::FROSTED
        );
        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn canvas_background_gradient_applies_and_undoes() {
        let (mut p, _) = project();
        let canvas = p.canvases[0].id;
        let before = p.clone();
        let red = Rgba8::new(255, 0, 0, 255);
        let gradient = estream_core::Paint::linear(red, Rgba8::WHITE);
        let applied = Command::UpdateCanvas {
            canvas,
            patch: CanvasPatch {
                background_paint: Some(gradient.clone()),
                ..Default::default()
            },
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.canvases[0].background_paint, Some(gradient));
        assert_eq!(
            p.canvases[0].background, red,
            "older versions see the first color"
        );
        let gradient_state = p.clone();

        // A solid paint clears the gradient.
        let blue = Rgba8::new(0, 0, 255, 255);
        let solid = Command::UpdateCanvas {
            canvas,
            patch: CanvasPatch {
                background_paint: Some(estream_core::Paint::solid(blue)),
                ..Default::default()
            },
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.canvases[0].background_paint, None);
        assert_eq!(p.canvases[0].background, blue);

        solid.inverse.apply(&mut p).unwrap();
        assert_eq!(p, gradient_state);
        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn removing_sound_heard_in_all_scenes_and_undo_restores_its_settings() {
        let (mut p, _) = project();
        add_source(&mut p);
        let mut desktop = SourceDef::new("Desktop Audio", "audio_output", serde_json::json!({}));
        desktop.audio.global = true;
        desktop.audio.volume_db = -12.5;
        desktop.audio.muted = true;
        desktop.audio.filters = vec![estream_project::FilterDef {
            id: "gate".into(),
            kind: "noise_gate".into(),
            enabled: true,
            settings: serde_json::json!({ "threshold_db": -40.0 }),
        }];
        let id = desktop.id;
        Command::AddSource {
            source: desktop,
            index: 0,
        }
        .apply(&mut p)
        .unwrap();
        let before = p.clone();

        let applied = Command::RemoveSource { source: id }.apply(&mut p).unwrap();
        assert!(p.source(id).is_none());

        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(
            p, before,
            "volume, mute, filters and list position come back"
        );
    }

    #[test]
    fn removing_active_scene_picks_fallback_and_undo_restores() {
        let (mut p, scene_a) = project();
        let canvas = p.canvases[0].id;
        let b = Scene::new("B", canvas);
        let b_id = b.id;
        Command::AddScene { scene: b, index: 1 }
            .apply(&mut p)
            .unwrap();
        let before = p.clone();
        let applied = Command::RemoveScene { scene: scene_a }
            .apply(&mut p)
            .unwrap();
        assert_eq!(p.canvases[0].active_scene, Some(b_id));
        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn move_into_own_descendant_is_rejected() {
        let (mut p, scene) = project();
        let inner = SceneItem::group("inner", vec![]);
        let inner_id = inner.id;
        let outer = SceneItem::group("outer", vec![inner]);
        let outer_id = outer.id;
        Command::AddItem {
            scene,
            parent: None,
            index: 0,
            item: outer,
        }
        .apply(&mut p)
        .unwrap();
        let err = Command::MoveItem {
            scene,
            item: outer_id,
            parent: Some(inner_id),
            index: 0,
        }
        .apply(&mut p)
        .unwrap_err();
        assert_eq!(err, CommandError::Cycle);
    }

    #[test]
    fn set_automation_is_undoable() {
        let (mut p, _) = project();
        let mut automation = estream_project::Automation::default();
        automation.macros.push(estream_project::Macro::new("BRB"));
        let applied = Command::SetAutomation {
            automation: automation.clone(),
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(p.automation, automation);
        assert_eq!(applied.changes, vec![Change::AutomationChanged]);
        applied.inverse.apply(&mut p).unwrap();
        assert!(p.automation.is_empty());
    }

    #[test]
    fn update_item_inverse_restores_only_patched_fields() {
        let (mut p, scene) = project();
        let src = add_source(&mut p);
        let item = SceneItem::source(src);
        let id = item.id;
        Command::AddItem {
            scene,
            parent: None,
            index: 0,
            item,
        }
        .apply(&mut p)
        .unwrap();
        let before = p.clone();
        let transform = ItemTransform {
            position: Vec2::new(10.0, 20.0),
            ..Default::default()
        };
        let a = Command::UpdateItem {
            scene,
            item: id,
            patch: ItemPatch {
                transform: Some(transform),
                opacity: Some(0.5),
                ..Default::default()
            },
        }
        .apply(&mut p)
        .unwrap();
        assert_eq!(a.changes, vec![Change::ItemChanged { scene, item: id }]);
        let it = p.scene(scene).unwrap().find_item(id).unwrap();
        assert_eq!(it.transform.position, Vec2::new(10.0, 20.0));
        assert_eq!(it.opacity, 0.5);
        a.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn masks_are_item_edits_that_undo_and_validate() {
        use estream_project::ItemMask;
        let (mut p, scene) = project();
        let src = add_source(&mut p);
        let item = SceneItem::source(src);
        let id = item.id;
        let group = SceneItem::group("G", Vec::new());
        let group_id = group.id;
        for (index, item) in [item, group].into_iter().enumerate() {
            Command::AddItem {
                scene,
                parent: None,
                index,
                item,
            }
            .apply(&mut p)
            .unwrap();
        }
        let before = p.clone();
        let set = |item, mask: Option<ItemMask>| Command::UpdateItem {
            scene,
            item,
            patch: ItemPatch {
                mask: Some(mask),
                ..Default::default()
            },
        };
        let a = set(id, Some(ItemMask::circle(1.0))).apply(&mut p).unwrap();
        let it = p.scene(scene).unwrap().find_item(id).unwrap();
        assert_eq!(it.mask, Some(ItemMask::circle(1.0)));
        a.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);

        // Bad numbers and groups are refused and change nothing.
        let mut bad = ItemMask::rounded(10.0);
        bad.shapes[0].feather = -1.0;
        assert!(set(id, Some(bad)).apply(&mut p).is_err());
        assert!(
            set(group_id, Some(ItemMask::circle(1.0)))
                .apply(&mut p)
                .is_err()
        );
        assert_eq!(p, before);

        // Over JSON, `null` removes the mask and a missing field leaves it alone.
        let clear: ItemPatch = serde_json::from_str(r#"{"mask":null}"#).unwrap();
        assert_eq!(clear.mask, Some(None));
        let untouched: ItemPatch = serde_json::from_str(r#"{"opacity":0.5}"#).unwrap();
        assert_eq!(untouched.mask, None);
        let json = serde_json::to_string(&set(id, Some(ItemMask::cut_corner()))).unwrap();
        assert_eq!(
            serde_json::from_str::<Command>(&json).unwrap(),
            set(id, Some(ItemMask::cut_corner()))
        );

        // Mask drags merge with mask edits only.
        let key = |patch: ItemPatch| {
            Command::UpdateItem {
                scene,
                item: id,
                patch,
            }
            .coalesce_key()
        };
        let mask_only = ItemPatch {
            mask: Some(None),
            ..Default::default()
        };
        let opacity_only = ItemPatch {
            opacity: Some(1.0),
            ..Default::default()
        };
        assert_eq!(key(mask_only.clone()), key(mask_only.clone()));
        assert_ne!(key(mask_only), key(opacity_only));
    }

    #[test]
    fn commands_serialize() {
        let cmd = Command::SetActiveScene {
            canvas: CanvasId::new(),
            scene: None,
        };
        let json = serde_json::to_string(&cmd).unwrap();
        assert!(json.contains("\"type\":\"set_active_scene\""));
        assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), cmd);
    }
}
