//! The Clutch document: project model (canvases, scenes, items, sources) and
//! its persistence (versioned JSON scene collections, migrations, recovery files).

pub mod animation;
pub mod automation;
pub mod import;
pub mod mask;
pub mod model;
pub mod persist;
pub mod soundboard;
pub mod transition;
pub mod variables;

pub use animation::{AnimationKind, Ease, ItemAnimation, ItemAnimations, MoveSettings};
pub use automation::shared::SharedMacros;
pub use automation::{
    Automation, Chord, Condition, GameEventKind, Macro, OutputKind, Step, StreamEventKind, Test,
    Toggle, Trigger, walk_steps, walk_steps_mut,
};
pub use mask::{
    Border, BorderPlacement, Glow, GlowPlacement, ItemMask, MaskEffects, MaskGeometry, MaskMode,
    MaskShape, Shadow,
};
pub use model::{
    AudioConfig, AudioFilterDef, Canvas, FilterDef, ItemContent, ItemFill, Monitoring, Project,
    ProjectAudio, PushToTalk, Scene, SceneItem, SourceDef, TalkMode,
};
pub use persist::{CURRENT_SCHEMA, LoadWarning, Loaded, PersistError};
pub use soundboard::{
    Again, Hear, Pad, PadAnimation, PadPage, PadSound, PadVisual, Place, Soundboard,
};
pub use transition::{Direction, SoundFade, SoundWindows, Transition, TransitionKind};
pub use variables::{Countdown, FileFilter, VarKind, VarValue, Variable};
