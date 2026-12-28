//! Face tracking for camera avatars, on the CPU and without sending pictures anywhere.
//!
//! [`FaceTracker`] finds one face in a camera frame and places 478 landmarks on it. [`FaceFilter`]
//! turns those into a steady head pose with blinks and mouth opening. [`FaceWorker`] runs both on
//! its own thread and hands every frame back together with its own result, so a caller can't pair a
//! picture with the face position of another one.

mod calm;
mod frame;
mod pose;
mod shapes;
mod tracker;
mod worker;

pub use frame::{Frame, FrameView};
pub use pose::{Expression, FaceFilter, FacePose, HeadPose};
pub use shapes::{SHAPES, Shape, Shapes};
pub use tracker::{FaceTracker, LANDMARKS, Landmarks};
pub use worker::{Face, FaceWorker, TrackedFrame, WorkerState};

#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    #[error("face model: {0}")]
    Model(String),
    #[error("camera frame is smaller than its size says")]
    Frame,
}

impl<T> From<ort::Error<T>> for FaceError {
    fn from(e: ort::Error<T>) -> Self {
        Self::Model(e.to_string())
    }
}
