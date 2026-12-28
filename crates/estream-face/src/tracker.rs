//! Finding a face and its landmarks: MediaPipe's BlazeFace detector and Face Mesh V2.
//!
//! The landmark model runs on every frame, on the area where the face was last seen. The detector
//! looks at every whole frame too: it finds the face when there is no such area, and notices at once
//! when tracking stayed behind on something that isn't the face. Checking only now and then would
//! leave the real face without its mask in between.

use crate::FaceError;
use crate::calm::Calm;
use crate::frame::{FrameView, Region};
use crate::shapes::{ShapeReader, Shapes};
use glam::Vec3;
use ort::environment::Environment;
use ort::logging::LogLevel;
use ort::session::Session;
use ort::value::TensorRef;
use std::sync::Mutex;

static DETECTOR: &[u8] = include_bytes!("../models/face_detector.onnx");
static MESH: &[u8] = include_bytes!("../models/face_landmarks.onnx");

/// Points on a face.
pub const LANDMARKS: usize = 478;
const DETECTOR_SIZE: usize = 128;
const MESH_SIZE: usize = 256;
/// Values per detector anchor: box center and size, then six points (eyes first).
const ANCHOR_VALUES: usize = 16;
const ANCHORS: usize = 896;
/// Outputs of the landmark model: the points, and how sure it is of a face (before the sigmoid).
/// `Identity_2`, also a single number, is something else: it is near 1 for a plain gray picture.
const POINTS: &str = "Identity";
const PRESENCE: &str = "Identity_1";
const MIN_SCORE: f32 = 0.5;
/// The area given to the landmark model, relative to the face.
const MARGIN: f32 = 1.5;

/// Landmarks of one face.
#[derive(Clone, Debug)]
pub struct Landmarks {
    /// [`LANDMARKS`] points: x and y in frame pixels, z in the same scale (smaller = closer).
    pub points: Vec<Vec3>,
    /// How sure the model is that this is a face (0–1, above 0.5).
    pub presence: f32,
    /// The expression.
    pub shapes: Shapes,
}

#[derive(Clone, Copy, Debug)]
struct Detection {
    x: f32,
    y: f32,
    size: f32,
    angle: f32,
}

pub struct FaceTracker {
    detector: Session,
    mesh: Session,
    input: Vec<f32>,
    region: Option<Region>,
    calm: Calm,
    shapes: ShapeReader,
}

/// Loads `onnxruntime.dll` from the program's own folder and nowhere else: Windows has an old one of
/// its own, and a search could pick up a stranger's.
#[cfg(windows)]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, FaceError> {
    let program = std::env::current_exe().map_err(|e| FaceError::Model(e.to_string()))?;
    let dll = program.with_file_name("onnxruntime.dll");
    if !dll.exists() {
        return Err(FaceError::Model("onnxruntime.dll is missing".into()));
    }
    ort::init_from(dll).map_err(|e| FaceError::Model(e.to_string()))
}

#[cfg(not(windows))]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, FaceError> {
    Ok(ort::init())
}

/// ONNX Runtime allows one environment per process, shared by every tracker.
fn environment() -> Result<Environment, FaceError> {
    static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);
    let mut slot = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(env) = &*slot {
        return Ok(env.clone());
    }
    let env = runtime()?
        .with_name("clutch")
        .with_telemetry(false)
        .build()?;
    env.set_log_level(LogLevel::Warning);
    Ok(slot.insert(env).clone())
}

fn session(env: &Environment, model: &[u8]) -> Result<Session, FaceError> {
    // One thread that never spins: the cores belong to the game and the encoder.
    Ok(Session::builder(env)?
        .with_intra_threads(1)?
        .with_inter_threads(1)?
        .with_intra_op_spinning(false)?
        .commit_from_memory(model)?)
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-50.0, 50.0)).exp())
}

impl FaceTracker {
    /// Loads both models (about 100 ms).
    pub fn new() -> Result<Self, FaceError> {
        let env = environment()?;
        Ok(Self {
            detector: session(&env, DETECTOR)?,
            mesh: session(&env, MESH)?,
            input: Vec::new(),
            region: None,
            calm: Calm::default(),
            shapes: ShapeReader::new(),
        })
    }

    /// Forgets the tracked face; the next frame is searched as a whole.
    pub fn reset(&mut self) {
        self.region = None;
        self.calm.reset();
    }

    /// The face in `frame`, or `None` when there is none the models are sure about.
    pub fn track(&mut self, frame: &FrameView<'_>) -> Result<Option<Landmarks>, FaceError> {
        let before = self.region.take();
        let mut found = match before {
            Some(region) => self.landmarks(frame, region)?,
            None => None,
        };
        let detections = self.detect(frame)?;
        // The detector misses faces from the side, so finding nothing proves nothing. Faces
        // that are all somewhere else mean that what is tracked isn't one.
        let drifted = found.as_ref().is_some_and(|face| {
            let r = region_of(&face.points);
            !detections.is_empty()
                && detections
                    .iter()
                    .all(|d| (d.x - r.x).hypot(d.y - r.y) > (d.size + r.size / MARGIN) / 2.0)
        });
        if found.is_none() || drifted {
            // The largest face is the one closest to the camera.
            self.calm.reset();
            found = match detections.iter().max_by(|a, b| a.size.total_cmp(&b.size)) {
                Some(d) => self.landmarks(
                    frame,
                    Region {
                        x: d.x,
                        y: d.y,
                        size: d.size * MARGIN,
                        angle: d.angle,
                    },
                )?,
                None => None,
            };
        }
        // The same cut as before while the head keeps still: moving it with the noise adds more.
        self.region = found.as_ref().map(|face| {
            let new = region_of(&face.points);
            before.filter(|old| old.nearly(&new)).unwrap_or(new)
        });
        Ok(found)
    }

    fn detect(&mut self, frame: &FrameView<'_>) -> Result<Vec<Detection>, FaceError> {
        let (w, h) = (frame.width as f32, frame.height as f32);
        let whole = Region {
            x: w / 2.0,
            y: h / 2.0,
            size: w.max(h),
            angle: 0.0,
        };
        frame.cut(whole, DETECTOR_SIZE, 2.0, -1.0, &mut self.input);
        let shape = [1, DETECTOR_SIZE, DETECTOR_SIZE, 3];
        let outputs = self.detector.run(ort::inputs![TensorRef::from_array_view((
            shape,
            &*self.input
        ))?])?;
        let (mut boxes, mut scores) = (None, None);
        for i in 0..outputs.len() {
            let (_, data) = outputs[i].try_extract_tensor::<f32>()?;
            match data.len() {
                n if n == ANCHORS * ANCHOR_VALUES => boxes = Some(data),
                ANCHORS => scores = Some(data),
                _ => {}
            }
        }
        let (Some(boxes), Some(scores)) = (boxes, scores) else {
            return Err(FaceError::Model("unexpected detector outputs".into()));
        };
        let n = DETECTOR_SIZE as f32;
        let faces = boxes
            .as_chunks::<ANCHOR_VALUES>()
            .0
            .iter()
            .zip(scores)
            .enumerate()
            .filter(|(_, (_, score))| sigmoid(**score) >= MIN_SCORE)
            .map(|(i, (b, _))| {
                let (ax, ay) = anchor(i);
                let at = |k: usize| whole.at((b[k] + ax) / n - 0.5, (b[k + 1] + ay) / n - 0.5);
                let ((x, y), eye0, eye1) = (at(0), at(4), at(6));
                Detection {
                    x,
                    y,
                    size: b[2].max(b[3]) / n * whole.size,
                    angle: (eye1.1 - eye0.1).atan2(eye1.0 - eye0.0),
                }
            })
            .collect();
        Ok(faces)
    }

    fn landmarks(
        &mut self,
        frame: &FrameView<'_>,
        region: Region,
    ) -> Result<Option<Landmarks>, FaceError> {
        let valid = [region.x, region.y, region.size, region.angle]
            .iter()
            .all(|v| v.is_finite());
        if !valid || region.size < 8.0 {
            return Ok(None);
        }
        frame.cut(region, MESH_SIZE, 1.0, 0.0, &mut self.input);
        self.calm.clean(region, MESH_SIZE, &mut self.input);
        let shape = [1, MESH_SIZE, MESH_SIZE, 3];
        let outputs = self.mesh.run(ort::inputs![TensorRef::from_array_view((
            shape,
            &*self.input
        ))?])?;
        let output = |name: &str| {
            let value = outputs.get(name).map(|v| v.try_extract_tensor::<f32>());
            value.transpose().map(|v| v.map(|(_, data)| data))
        };
        let (Some(points), Some([presence])) = (output(POINTS)?, output(PRESENCE)?) else {
            return Err(FaceError::Model("unexpected landmark outputs".into()));
        };
        if points.len() != LANDMARKS * 3 {
            return Err(FaceError::Model("unexpected number of landmarks".into()));
        }
        let presence = sigmoid(*presence);
        tracing::trace!(presence, "face presence");
        let n = MESH_SIZE as f32;
        let points: Vec<Vec3> = points
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                let (x, y) = region.at(p[0] / n - 0.5, p[1] / n - 0.5);
                Vec3::new(x, y, p[2] / n * region.size)
            })
            .collect();
        if presence < MIN_SCORE || !plausible(&points, frame, region) {
            return Ok(None);
        }
        Ok(Some(Landmarks {
            shapes: self.shapes.read(&points),
            points,
            presence,
        }))
    }
}

/// Center of detector anchor `i`, in detector pixels: 2 per cell on a 16 × 16 grid, then 6 on 8 × 8.
fn anchor(i: usize) -> (f32, f32) {
    let (cell, side) = if i < 512 {
        (i / 2, 16)
    } else {
        ((i - 512) / 6, 8)
    };
    let step = (DETECTOR_SIZE / side) as f32;
    (
        ((cell % side) as f32 + 0.5) * step,
        ((cell / side) as f32 + 0.5) * step,
    )
}

/// Landmarks that can be a face: finite, in the frame, and about as large as the area searched.
fn plausible(points: &[Vec3], frame: &FrameView<'_>, searched: Region) -> bool {
    let r = region_of(points);
    let share = r.size / MARGIN / searched.size;
    points.iter().all(|p| p.is_finite())
        && (0.0..frame.width as f32).contains(&r.x)
        && (0.0..frame.height as f32).contains(&r.y)
        && (0.25..1.2).contains(&share)
}

/// Where to look for the same face in the next frame.
fn region_of(points: &[Vec3]) -> Region {
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in points {
        min = min.min(*p);
        max = max.max(*p);
    }
    let (center, size) = ((min + max) / 2.0, max - min);
    let eyes = points[crate::pose::EYE_LEFT] - points[crate::pose::EYE_RIGHT];
    Region {
        x: center.x,
        y: center.y,
        size: size.x.max(size.y) * MARGIN,
        angle: eyes.y.atan2(eyes.x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;

    #[test]
    fn the_landmark_model_itself_refuses_plain_pictures() {
        let mut tracker = FaceTracker::new().unwrap();
        for level in [0, 60, 128, 200, 255] {
            let mut data = vec![level; 256 * 256];
            data.extend(vec![128; 256 * 128]);
            let frame = Frame {
                data,
                width: 256,
                height: 256,
                stride: 256,
                full_range: true,
                ..Frame::default()
            };
            let region = Region {
                x: 128.0,
                y: 128.0,
                size: 200.0,
                angle: 0.0,
            };
            let found = tracker.landmarks(&frame.view().unwrap(), region).unwrap();
            assert!(found.is_none(), "level {level}");
        }
    }

    #[test]
    fn anchors_cover_the_detector_picture() {
        assert_eq!(anchor(0), (4.0, 4.0));
        assert_eq!(anchor(511), (124.0, 124.0));
        assert_eq!(anchor(512), (8.0, 8.0));
        assert_eq!(anchor(ANCHORS - 1), (120.0, 120.0));
    }
}
