//! From landmarks to what moves a character: head position, rotation, blinks and mouth opening.

use crate::tracker::Landmarks;
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};

// Landmark numbers of the face mesh. Left and right are the person's own.
pub(crate) const EYE_RIGHT: usize = 33;
pub(crate) const EYE_LEFT: usize = 263;
const FOREHEAD: usize = 10;
const CHIN: usize = 152;
const SIDE_RIGHT: usize = 234;
const SIDE_LEFT: usize = 454;
/// Upper lid, lower lid, outer corner, inner corner.
const LIDS_RIGHT: [usize; 4] = [159, 145, 33, 133];
const LIDS_LEFT: [usize; 4] = [386, 374, 263, 362];
/// Upper lip, lower lip, corners (inner edge of the lips).
const LIPS: [usize; 4] = [13, 14, 78, 308];

/// Beyond this turn the far eye can't be seen well, and the near one is used for both.
const ONE_EYE_YAW: f32 = 0.6;

/// Where the head is and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadPose {
    /// Middle of the head between its sides, in frame pixels.
    pub center: Vec2,
    /// Distance between the outer eye corners in pixels, not shortened when the head turns.
    pub eye_span: f32,
    /// Radius around `center` that holds every landmark, in pixels.
    pub radius: f32,
    /// Turn from facing the camera, with x to the picture's right, y up and z towards the viewer.
    pub rotation: Quat,
}

impl HeadPose {
    /// Turn towards the picture's right, up, and tilt counterclockwise, in radians.
    pub fn yaw_pitch_roll(&self) -> (f32, f32, f32) {
        let (yaw, pitch, roll) = self.rotation.to_euler(EulerRot::YXZ);
        (yaw, -pitch, roll)
    }

    fn of(points: &[Vec3]) -> Option<Self> {
        let up_space = |i: usize| Vec3::new(points[i].x, -points[i].y, -points[i].z);
        let eyes = up_space(EYE_LEFT) - up_space(EYE_RIGHT);
        let x = eyes.try_normalize()?;
        let up = up_space(FOREHEAD) - up_space(CHIN);
        let z = x.cross(up).try_normalize()?;
        let center = (points[SIDE_RIGHT] + points[SIDE_LEFT]).truncate() / 2.0;
        let radius = points
            .iter()
            .map(|p| p.truncate().distance(center))
            .fold(0.0, f32::max);
        Some(Self {
            center,
            eye_span: eyes.length(),
            radius,
            rotation: Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize(),
        })
    }
}

/// Everything a character copies from the face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FacePose {
    pub head: HeadPose,
    /// The person's left and right eye: 0 = closed, 1 = open.
    pub eye_left: f32,
    pub eye_right: f32,
    /// 0 = closed, 1 = wide open.
    pub mouth: f32,
}

/// How far apart two points are, relative to the distance of two others.
fn ratio(points: &[Vec3], [a, b, c, d]: [usize; 4]) -> f32 {
    points[a].distance(points[b]) / points[c].distance(points[d]).max(1e-3)
}

/// How open an eye is, learned per person: people's eyes differ more than a blink changes them.
#[derive(Clone, Copy, Debug)]
struct EyeRange {
    open: f32,
}

impl EyeRange {
    fn openness(&mut self, ratio: f32, dt: f32) -> f32 {
        // Quick to learn wider eyes, slow to forget them, so long blinks don't become "open".
        let time = if ratio > self.open { 0.15 } else { 20.0 };
        self.open += (ratio - self.open) * blend(dt, time);
        self.open = self.open.clamp(0.12, 0.5);
        ((ratio / self.open - 0.35) / 0.45).clamp(0.0, 1.0)
    }
}

/// Share of the way to a new value after `dt` seconds with time constant `time`.
fn blend(dt: f32, time: f32) -> f32 {
    1.0 - (-dt / time.max(1e-4)).exp()
}

/// Time constant for a value moving at `speed`: steady while still, almost none in fast moves
/// (the "1 euro filter"). `still` is the time constant at rest.
fn time_constant(still: f32, speed: f32, response: f32) -> f32 {
    still / (1.0 + speed * response)
}

/// Steadies poses from frame to frame. Reset it when the face was lost.
#[derive(Clone, Debug)]
pub struct FaceFilter {
    last: Option<FacePose>,
    eyes: [EyeRange; 2],
}

impl Default for FaceFilter {
    fn default() -> Self {
        Self {
            last: None,
            eyes: [EyeRange { open: 0.26 }; 2],
        }
    }
}

impl FaceFilter {
    /// Starts over at the next pose. What was learned about the eyes stays.
    pub fn reset(&mut self) {
        self.last = None;
    }

    /// The steadied pose, `dt` seconds after the previous one. `None` for landmarks without a pose.
    pub fn update(&mut self, face: &Landmarks, dt: f32) -> Option<FacePose> {
        let p = &face.points;
        let head = HeadPose::of(p)?;
        let dt = if dt.is_finite() {
            dt.clamp(0.001, 0.5)
        } else {
            0.033
        };
        let mut left = self.eyes[0].openness(ratio(p, LIDS_LEFT), dt);
        let mut right = self.eyes[1].openness(ratio(p, LIDS_RIGHT), dt);
        // Turned to the picture's right, the person's left eye is the far one.
        let (yaw, _, _) = head.yaw_pitch_roll();
        if yaw > ONE_EYE_YAW {
            left = right;
        } else if yaw < -ONE_EYE_YAW {
            right = left;
        }
        let new = FacePose {
            head,
            eye_left: left,
            eye_right: right,
            mouth: ((ratio(p, LIPS) - 0.05) / 0.5).clamp(0.0, 1.0),
        };
        let pose = match &self.last {
            Some(last) => steady(last, &new, dt),
            None => new,
        };
        self.last = Some(pose);
        Some(pose)
    }
}

fn steady(last: &FacePose, new: &FacePose, dt: f32) -> FacePose {
    let (a, b) = (&last.head, &new.head);
    // Speeds in eye spans and radians per second.
    let moved = a.center.distance(b.center) / b.eye_span.max(1.0) / dt;
    let turned = a.rotation.angle_between(b.rotation) / dt;
    let k = blend(dt, time_constant(0.08, moved, 4.0));
    let turn = blend(dt, time_constant(0.1, turned, 2.5));
    let face = blend(dt, 0.02);
    let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
    FacePose {
        head: HeadPose {
            center: a.center.lerp(b.center, k),
            eye_span: mix(a.eye_span, b.eye_span, k),
            // Never smaller than the face is now: masks use it to cover.
            radius: mix(a.radius, b.radius, k).max(b.radius),
            rotation: a.rotation.slerp(b.rotation, turn).normalize(),
        },
        eye_left: mix(last.eye_left, new.eye_left, face),
        eye_right: mix(last.eye_right, new.eye_right, face),
        mouth: mix(last.mouth, new.mouth, face),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LANDMARKS;

    /// A made-up face with the points poses use, turned and moved (y up, z to the viewer).
    fn face(rotation: Quat, center: Vec2, lids: f32, lips: f32) -> Landmarks {
        let mut p = vec![Vec3::ZERO; LANDMARKS];
        let mut set = |i: usize, x: f32, y: f32, z: f32| p[i] = Vec3::new(x, y, z);
        set(FOREHEAD, 0.0, 80.0, 0.0);
        set(CHIN, 0.0, -90.0, 0.0);
        set(SIDE_RIGHT, -75.0, 0.0, 0.0);
        set(SIDE_LEFT, 75.0, 0.0, 0.0);
        for (s, [top, bottom, outer, inner]) in [(-1.0, LIDS_RIGHT), (1.0, LIDS_LEFT)] {
            set(top, s * 32.0, 20.0 + lids * 14.0, 0.0);
            set(bottom, s * 32.0, 20.0 - lids * 14.0, 0.0);
            set(outer, s * 46.0, 20.0, 0.0);
            set(inner, s * 18.0, 20.0, 0.0);
        }
        let [top, bottom, a, b] = LIPS;
        set(top, 0.0, -45.0 + lips * 25.0, 0.0);
        set(bottom, 0.0, -45.0 - lips * 25.0, 0.0);
        set(a, -25.0, -45.0, 0.0);
        set(b, 25.0, -45.0, 0.0);
        for q in &mut p {
            let v = rotation * *q;
            *q = Vec3::new(center.x + v.x, center.y - v.y, -v.z);
        }
        Landmarks {
            points: p,
            presence: 1.0,
        }
    }

    const AT: Vec2 = Vec2::new(300.0, 200.0);

    #[test]
    fn rotation_position_and_size_are_recovered() {
        for (yaw, pitch, roll) in [(0.0, 0.0, 0.0), (0.7, 0.0, 0.0), (-0.4, 0.3, 0.2)] {
            let turn = Quat::from_euler(EulerRot::YXZ, yaw, -pitch, roll);
            let pose = FaceFilter::default()
                .update(&face(turn, AT, 0.26, 0.0), 0.033)
                .unwrap();
            let (y, p, r) = pose.head.yaw_pitch_roll();
            assert!((y - yaw).abs() < 0.01 && (p - pitch).abs() < 0.01 && (r - roll).abs() < 0.01);
            assert!(pose.head.center.distance(AT) < 0.1);
            assert!((pose.head.eye_span - 92.0).abs() < 0.1);
        }
    }

    #[test]
    fn blinks_and_mouth_follow() {
        let mut f = FaceFilter::default();
        let mut run = |lids, lips, frames| {
            let mut last = None;
            for _ in 0..frames {
                last = f.update(&face(Quat::IDENTITY, AT, lids, lips), 0.033);
            }
            last.unwrap()
        };
        let open = run(0.3, 0.0, 30);
        assert!(open.eye_left > 0.95 && open.eye_right > 0.95 && open.mouth < 0.05);
        let shut = run(0.04, 0.6, 4);
        assert!(shut.eye_left < 0.1 && shut.eye_right < 0.1 && shut.mouth > 0.95);
        // Two seconds with closed eyes don't teach that closed is open.
        assert!(run(0.04, 0.0, 60).eye_left < 0.1);
    }

    #[test]
    fn narrow_eyes_count_as_open_after_a_while() {
        let mut f = FaceFilter::default();
        let mut last = 0.0;
        for _ in 0..30 * 40 {
            last = f
                .update(&face(Quat::IDENTITY, AT, 0.14, 0.0), 0.033)
                .unwrap()
                .eye_left;
        }
        assert!(last > 0.9, "{last}");
    }

    #[test]
    fn jitter_is_steadied_and_fast_moves_are_not_delayed() {
        let mut f = FaceFilter::default();
        let mut at = |x: f32| {
            f.update(&face(Quat::IDENTITY, AT + Vec2::X * x, 0.26, 0.0), 0.033)
                .unwrap()
                .head
                .center
                .x
                - AT.x
        };
        at(0.0);
        let shake = (0..40)
            .map(|i| at(if i % 2 == 0 { 0.6 } else { -0.6 }).abs())
            .skip(10)
            .fold(0.0, f32::max);
        assert!(shake < 0.3, "{shake}");
        // A jump of more than a head width in one frame is followed at once.
        assert!(at(150.0) > 145.0);
    }

    #[test]
    fn the_radius_never_lags_behind_a_growing_face() {
        let mut f = FaceFilter::default();
        f.update(&face(Quat::IDENTITY, AT, 0.26, 0.0), 0.033);
        let mut near = face(Quat::IDENTITY, AT, 0.26, 0.0);
        for p in &mut near.points {
            *p = (*p - AT.extend(0.0)) * 1.3 + AT.extend(0.0);
        }
        let want = HeadPose::of(&near.points).unwrap().radius;
        assert!(f.update(&near, 0.033).unwrap().head.radius >= want);
    }

    #[test]
    fn points_in_one_spot_have_no_pose() {
        let flat = Landmarks {
            points: vec![Vec3::ONE; LANDMARKS],
            presence: 1.0,
        };
        assert!(FaceFilter::default().update(&flat, 0.033).is_none());
    }
}
