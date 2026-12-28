//! Avatars: 3D characters that copy a tracked face, to show instead of it or as a mask over it.
//!
//! [`BUILT_IN`] lists Clutch's own characters. A [`Character`] is one of them on the GPU, shared by
//! every avatar using it. An [`Avatar`] draws it for one camera with the pose from `estream-face`.
//!
//! As a mask, a character always covers every point of the tracked face, whatever its size setting.

mod avatar;
mod built_in;
mod character;

pub use avatar::{Avatar, Character, Look};
pub use built_in::{BUILT_IN, BuiltIn, Style};
pub use character::{CharacterData, CharacterError, Part, Role};
