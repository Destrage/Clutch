//! Montages for Clutch (see the `add-montage-editor` OpenSpec change): the timeline model and
//! its edits, finding highlights, beat detection, assembling a montage, rendering and export.
//!
//! Nothing here touches the live studio engine; montage work runs on its own threads.

pub mod assemble;
pub mod audio;
pub mod beats;
pub mod export;
pub mod history;
pub mod model;
pub mod overlay;
pub mod preview;
pub mod render;
pub mod scan;
pub mod short;

pub use history::{History, MontageCommand};
pub use model::{
    Anchor, Crop, Fitted, Format, FrameAt, Framing, Mix, Montage, MontageError, Music, Place,
    Placed, Role, Segment, Shape, Title, TitleStyle, Transition,
};
pub use overlay::{LayerPicture, LayerSource, Overlay, Span};
