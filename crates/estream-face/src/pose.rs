//! From landmarks to what moves a character: head position, rotation, blinks, mouth and expression.

use crate::shapes::{Shape, Shapes};
use crate::tracker::Landmarks;
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};

// Landmark numbers of the face mesh. Left and right are the person's own.
pub(crate) const EYE_RIGHT: usize = 33;
pub(crate) const EYE_LEFT: usize = 263;
const SIDE_RIGHT: usize = 234;
const SIDE_LEFT: usize = 454;
/// The same spots on the right and left, on parts that hardly move with the expression. Many of
/// them, because each one shakes with the noise of the picture.
const PAIRS: [[usize; 2]; 13] = [
    [33, 263],
    [133, 362],
    [234, 454],
    [127, 356],
    [93, 323],
    [162, 389],
    [21, 251],
    [54, 284],
    [103, 332],
    [67, 297],
    [109, 338],
    [116, 345],
    [123, 352],
];
/// High and low on the head. The chin isn't among them: talking would make the head nod.
const HIGH: [usize; 9] = [10, 109, 338, 67, 297, 103, 332, 54, 284];
const LOW: [usize; 8] = [2, 98, 327, 164, 93, 323, 132, 361];
/// The low points lie further back than the high ones, which looks like this turn (radians).
const FORWARD: f32 = -0.145;
/// Upper lid, lower lid, outer corner, inner corner.
const LIDS_RIGHT: [usize; 4] = [159, 145, 33, 133];
const LIDS_LEFT: [usize; 4] = [386, 374, 263, 362];
/// Upper and lower inner edge of the lips.
const LIPS: [[usize; 2]; 5] = [[13, 14], [82, 87], [312, 317], [81, 178], [311, 402]];

/// Beyond this turn the far eye can't be seen well, and the near one is used for both.
const ONE_EYE_YAW: f32 = 0.6;

/// Difference between the eyes from which it counts as a wink.
const WINK: f32 = 0.6;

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

fn mean(points: &[Vec3], of: &[usize]) -> Vec3 {
    of.iter().map(|i| points[*i]).sum::<Vec3>() / of.len() as f32
}

/// Radius around `center` that holds every point.
fn reach(points: &[Vec3], center: Vec2) -> f32 {
    let far = |p: &Vec3| p.truncate().distance(center);
    points.iter().map(far).fold(0.0, f32::max)
}

impl HeadPose {
    /// Turn towards the picture's right, up, and tilt counterclockwise, in radians.
    pub fn yaw_pitch_roll(&self) -> (f32, f32, f32) {
        let (yaw, pitch, roll) = self.rotation.to_euler(EulerRot::YXZ);
        (yaw, -pitch, roll)
    }

    fn of(points: &[Vec3]) -> Option<Self> {
        let flip = Vec3::new(1.0, -1.0, -1.0);
        let across: Vec3 = PAIRS.iter().map(|[r, l]| points[*l] - points[*r]).sum();
        let x = (across * flip).try_normalize()?;
        let up = (mean(points, &HIGH) - mean(points, &LOW)) * flip;
        let z = x.cross(up).try_normalize()?;
        let rotation = Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z));
        let center = (points[SIDE_RIGHT] + points[SIDE_LEFT]).truncate() / 2.0;
        Some(Self {
            center,
            eye_span: points[EYE_LEFT].distance(points[EYE_RIGHT]),
            radius: reach(points, center),
            rotation: (rotation * Quat::from_rotation_x(FORWARD)).normalize(),
        })
    }
}

/// What the face says besides blinking and opening the mouth. Everything is 0 for the person's
/// usual face.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Expression {
    /// -1 = corners of the mouth down, 1 = a wide smile.
    pub smile: f32,
    /// 1 = lips pursed, as in "oo".
    pub pucker: f32,
    /// The person's left and right eyebrow: -1 = down, 1 = raised.
    pub brow_left: f32,
    pub brow_right: f32,
    /// Where the eyes look, -1 to 1: x to the picture's right, y up.
    pub look: Vec2,
}

impl Expression {
    fn list(&self) -> [f32; 6] {
        let Vec2 { x, y } = self.look;
        [
            self.smile,
            self.pucker,
            self.brow_left,
            self.brow_right,
            x,
            y,
        ]
    }

    fn from_list([smile, pucker, brow_left, brow_right, x, y]: [f32; 6]) -> Self {
        Self {
            smile,
            pucker,
            brow_left,
            brow_right,
            look: Vec2::new(x, y),
        }
    }

    /// Between this one (`t` = 0) and `other` (`t` = 1).
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let (a, b) = (self.list(), other.list());
        Self::from_list(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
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
    pub expression: Expression,
}

/// How far apart two points are, relative to the distance of two others.
fn ratio(points: &[Vec3], [a, b, c, d]: [usize; 4]) -> f32 {
    points[a].distance(points[b]) / points[c].distance(points[d]).max(1e-3)
}

/// How open an eye is, learned per person: people's eyes differ more than a blink changes them.
#[derive(Clone, Copy, Debug)]
struct EyeRange {
    open: f32,
    /// How long this eye has been watched, in seconds.
    seen: f32,
}

impl EyeRange {
    fn openness(&mut self, ratio: f32, dt: f32) -> f32 {
        // Quick to learn wider eyes, slow to forget them, so long blinks don't become "open". The
        // first seconds replace the guess it starts with.
        let time = if ratio > self.open {
            0.15
        } else {
            (0.5 + 4.0 * self.seen).min(20.0)
        };
        self.seen += dt;
        self.open += (ratio - self.open) * blend(dt, time);
        self.open = self.open.clamp(0.12, 0.5);
        ((ratio / self.open - 0.35) / 0.45).clamp(0.0, 1.0)
    }
}

/// The gap between closed lips, learned per person: a beard, thin lips or little light leave one.
#[derive(Clone, Copy, Debug)]
struct LipRange {
    closed: f32,
    seen: f32,
}

impl LipRange {
    /// `gap` between the lips in eye spans.
    fn openness(&mut self, gap: f32, dt: f32) -> f32 {
        // Lips come together all the time while talking: the smallest gaps are the closed mouth.
        let time = if gap < self.closed {
            0.1
        } else {
            (1.0 + 4.0 * self.seen).min(30.0)
        };
        self.seen += dt;
        // A mouth that stays open is not a closed one.
        self.closed += (gap.min(0.1) - self.closed) * blend(dt, time);
        ((gap - self.closed - 0.025) / 0.25).clamp(0.0, 1.0)
    }
}

/// The usual value of something that expressions change both ways, learned per person.
#[derive(Clone, Copy, Debug, Default)]
struct Usual {
    value: f32,
    seen: f32,
}

impl Usual {
    /// How far `value` is from the usual, where `range` counts as 1 (between -1 and 1). The usual
    /// stays within `most`: someone who is smiling when the camera starts doesn't look sad later.
    fn change(&mut self, value: f32, (range, most): (f32, f32), dt: f32) -> f32 {
        if self.seen == 0.0 {
            self.value = value.clamp(-most, most);
        }
        self.seen += dt;
        let change = (value - self.value) / range;
        // Expressions pass, so what is far off teaches little.
        let time = (0.3 + self.seen).min(40.0) * (1.0 + 2.0 * change.abs().min(2.0));
        self.value += (value - self.value) * blend(dt, time);
        self.value = self.value.clamp(-most, most);
        // Small changes are noise, not an expression.
        ((change.abs() - 0.2).max(0.0) / 0.8).min(1.0) * change.signum()
    }
}

/// Share of the way to a new value after `dt` seconds with time constant `time`.
fn blend(dt: f32, time: f32) -> f32 {
    1.0 - (-dt / time.max(1e-4)).exp()
}

/// Decides how much of a new measurement to follow. It learns how noisy the measurements are: in
/// good light it hardly delays anything, in a dark room it holds still what only shakes. Real moves
/// go further than the noise, or keep going the same way, and are followed quickly.
#[derive(Clone, Copy, Debug, Default)]
struct Steady {
    step: Vec3,
    velocity: Vec3,
    noise: f32,
}

/// Noise is never thought to be more than this (radians or eye spans), or moves would drown in it.
const MAX_NOISE: f32 = 0.08;

impl Steady {
    /// Share of the way to go. `step` is the change since the last measurement, `off` the distance
    /// from what is shown, both in units where 1 is a large move.
    fn share(&mut self, step: Vec3, off: Vec3, dt: f32) -> f32 {
        // Moves go on from frame to frame and noise turns back: the change of the change tells them
        // apart. Its spread is that of the noise times the root of 6.
        let turned_back = (step - self.step).length() / 6f32.sqrt();
        let noise = turned_back.min(MAX_NOISE);
        self.noise += (noise - self.noise) * blend(dt, 0.5);
        self.step = step;
        self.velocity = self.velocity.lerp(step / dt, blend(dt, 0.12));

        let n = self.noise;
        let still = 0.04 + 0.5 * n / (n + 0.02);
        let speed = (self.velocity.length() - 8.0 * n).max(0.0);
        let far = (off.length() - 3.0 * n).max(0.0);
        blend(dt, still / (1.0 + 4.0 * speed + 40.0 * far))
    }
}

/// Steadies poses from frame to frame. Reset it when the face was lost.
#[derive(Clone, Debug)]
pub struct FaceFilter {
    /// The last pose as measured, and as shown.
    last: Option<(FacePose, FacePose)>,
    center: Steady,
    size: Steady,
    turn: Steady,
    /// Mouth, both eyes, then the expression.
    face: [Steady; 9],
    eyes: [EyeRange; 2],
    lips: LipRange,
    expression: [Usual; 6],
    /// The movements with the worst noise taken out.
    shapes: Option<Shapes>,
}

impl Default for FaceFilter {
    fn default() -> Self {
        Self {
            last: None,
            center: Steady::default(),
            size: Steady::default(),
            turn: Steady::default(),
            face: [Steady::default(); 9],
            eyes: [EyeRange {
                open: 0.26,
                seen: 0.0,
            }; 2],
            lips: LipRange {
                closed: 0.03,
                seen: 0.0,
            },
            expression: [Usual::default(); 6],
            shapes: None,
        }
    }
}

impl FaceFilter {
    /// Starts over at the next pose. What was learned about the person and the light stays.
    pub fn reset(&mut self) {
        self.last = None;
        self.shapes = None;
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
        // People blink with both eyes, and one eye is often measured a little lower. Only a clear
        // difference is a wink.
        if (left - right).abs() < WINK {
            left = (left + right) / 2.0;
            right = left;
        }
        // Heights on the face, whatever way the head is turned.
        let up = head.rotation * Vec3::Y * Vec3::new(1.0, -1.0, -1.0);
        let span = head.eye_span.max(1.0);
        let gaps = LIPS
            .iter()
            .map(|[a, b]| (p[*a] - p[*b]).dot(up))
            .sum::<f32>();
        let gap = (gaps / LIPS.len() as f32 / span).max(0.0);
        let mouth = self.lips.openness(gap, dt);
        let new = FacePose {
            head,
            eye_left: left,
            eye_right: right,
            mouth,
            expression: self.expression(&face.shapes, dt),
        };
        let pose = match self.last {
            Some((measured, shown)) => self.steady(&measured, &shown, &new, dt),
            None => new,
        };
        self.last = Some((new, pose));
        Some(pose)
    }

    fn expression(&mut self, s: &Shapes, dt: f32) -> Expression {
        use Shape::*;
        // Eyebrows and eyes shake most in a dark picture. A moment's delay doesn't show on them.
        let k = blend(dt, 0.07);
        let mut calm = self.shapes.unwrap_or(*s);
        calm.0
            .iter_mut()
            .zip(&s.0)
            .for_each(|(c, s)| *c += (s - *c) * k);
        self.shapes = Some(calm);
        let s = &calm;
        let raised = |outer: Shape| s.both(BrowInnerUp, outer);
        // Each value with how much of it counts as a full one, and how much can be a usual face.
        let values = [
            (
                s.both(SmileLeft, SmileRight) - s.both(FrownLeft, FrownRight),
                (0.55, 0.2),
            ),
            (s.get(Pucker).max(s.get(Funnel)), (0.6, 0.3)),
            (raised(BrowOuterUpLeft) - s.get(BrowDownLeft), (0.45, 0.35)),
            (
                raised(BrowOuterUpRight) - s.get(BrowDownRight),
                (0.45, 0.35),
            ),
            // The person's left is the picture's right.
            (
                s.both(LookOutLeft, LookInRight) - s.both(LookInLeft, LookOutRight),
                (0.7, 0.3),
            ),
            // Looking down at the screen all the time is this person's straight ahead.
            (
                s.both(LookUpLeft, LookUpRight) - s.both(LookDownLeft, LookDownRight),
                (0.6, 0.6),
            ),
        ];
        let mut list = [0.0; 6];
        for ((to, usual), (value, scale)) in list.iter_mut().zip(&mut self.expression).zip(values) {
            *to = usual.change(value, scale, dt);
        }
        list[1] = list[1].max(0.0);
        // A wide smile pulls the eyebrows down a little, which looks angry on a character.
        for i in [2, 3] {
            if list[i] < 0.0 {
                list[i] *= 1.0 - 0.8 * list[0].max(0.0);
            }
        }
        Expression::from_list(list)
    }

    fn steady(&mut self, before: &FacePose, last: &FacePose, new: &FacePose, dt: f32) -> FacePose {
        let (m, a, b) = (&before.head, &last.head, &new.head);
        let span = b.eye_span.max(1.0);
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let line = |v: f32| Vec3::X * v;

        let away = |from: Vec2| ((b.center - from) / span).extend(0.0);
        let k = self.center.share(away(m.center), away(a.center), dt);
        let center = a.center.lerp(b.center, k);

        let grown = |from: f32| line((b.eye_span - from) / span);
        let k = self.size.share(grown(m.eye_span), grown(a.eye_span), dt);
        let eye_span = mix(a.eye_span, b.eye_span, k);

        let turned = |from: Quat| {
            let turn = b.rotation * from.inverse();
            // The short way round.
            (if turn.w < 0.0 { -turn } else { turn }).to_scaled_axis()
        };
        let k = self.turn.share(turned(m.rotation), turned(a.rotation), dt);
        let rotation = a.rotation.slerp(b.rotation, k).normalize();

        // Masks use the radius to cover the face: it grows at once and shrinks slowly, or the mask
        // would pump with the noise.
        let needed = b.radius + b.center.distance(center);
        let radius = mix(a.radius, needed, blend(dt, 1.0)).max(needed);

        // Expressions are small, quick moves: a third of a head turn's delay.
        let mut value = |i: usize, m: f32, a: f32, b: f32| {
            let k = self.face[i].share(line((b - m) / 3.0), line((b - a) / 3.0), dt);
            mix(a, b, k)
        };
        let (m, a, b) = (
            before.expression.list(),
            last.expression.list(),
            new.expression.list(),
        );
        let expression =
            Expression::from_list(std::array::from_fn(|i| value(3 + i, m[i], a[i], b[i])));
        FacePose {
            head: HeadPose {
                center,
                eye_span,
                radius,
                rotation,
            },
            eye_left: value(1, before.eye_left, last.eye_left, new.eye_left),
            eye_right: value(2, before.eye_right, last.eye_right, new.eye_right),
            mouth: value(0, before.mouth, last.mouth, new.mouth),
            expression,
        }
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
        for i in HIGH {
            set(i, 0.0, 80.0, 0.0);
        }
        for i in LOW {
            set(i, 0.0, -40.0, 120.0 * FORWARD.tan());
        }
        let place = |i: usize| match i {
            _ if HIGH.contains(&i) => (80.0, 0.0),
            _ if LOW.contains(&i) => (-40.0, 120.0 * FORWARD.tan()),
            _ => (0.0, 0.0),
        };
        for [r, l] in PAIRS {
            for (i, x) in [(r, -75.0), (l, 75.0)] {
                let (y, z) = place(i);
                set(i, x, y, z);
            }
        }
        for (s, [top, bottom, outer, inner]) in [(-1.0, LIDS_RIGHT), (1.0, LIDS_LEFT)] {
            set(top, s * 32.0, 20.0 + lids * 14.0, 0.0);
            set(bottom, s * 32.0, 20.0 - lids * 14.0, 0.0);
            set(outer, s * 46.0, 20.0, 0.0);
            set(inner, s * 18.0, 20.0, 0.0);
        }
        for [top, bottom] in LIPS {
            set(top, 0.0, -45.0 + lips * 25.0, 0.0);
            set(bottom, 0.0, -45.0 - lips * 25.0, 0.0);
        }
        for q in &mut p {
            let v = rotation * *q;
            *q = Vec3::new(center.x + v.x, center.y - v.y, -v.z);
        }
        Landmarks {
            points: p,
            presence: 1.0,
            shapes: Default::default(),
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
    fn narrow_eyes_are_learned_within_seconds_at_the_start() {
        let mut f = FaceFilter::default();
        let mut eyes = |lids: f32| {
            let pose = f.update(&face(Quat::IDENTITY, AT, lids, 0.0), 0.033);
            pose.unwrap().eye_left
        };
        let open = (0..60).map(|_| eyes(0.16)).last().unwrap();
        assert!(open > 0.85, "{open}");
        let shut = (0..5).map(|_| eyes(0.03)).last().unwrap();
        assert!(shut < 0.1, "{shut}");
    }

    #[test]
    fn uneven_eyes_open_together_and_a_wink_stays_a_wink() {
        let mut uneven = face(Quat::IDENTITY, AT, 0.26, 0.0);
        let shut = face(Quat::IDENTITY, AT, 0.02, 0.0);
        let mut lid = |share: f32| {
            for i in &LIDS_LEFT[..2] {
                let open = face(Quat::IDENTITY, AT, 0.26, 0.0).points[*i];
                uneven.points[*i] = shut.points[*i].lerp(open, share);
            }
            FaceFilter::default().update(&uneven, 0.033).unwrap()
        };
        let pose = lid(0.7);
        assert_eq!(pose.eye_left, pose.eye_right);
        let pose = lid(0.0);
        assert!(pose.eye_left < 0.1 && pose.eye_right > 0.9, "{pose:?}");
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

    /// A dark room: every measurement is off by a few degrees and percent.
    #[test]
    fn noise_is_held_still_and_a_real_turn_is_followed_soon() {
        let mut seed = 77u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0
        };
        for strength in [0.0, 0.03, 0.06] {
            let mut f = FaceFilter::default();
            let mut at = |yaw: f32| {
                let turn = Quat::from_euler(
                    EulerRot::YXZ,
                    yaw + noise() * strength,
                    noise() * strength,
                    0.0,
                );
                let off = Vec2::new(noise(), noise()) * strength * 60.0;
                let pose = f.update(&face(turn, AT + off, 0.26, 0.0), 0.033).unwrap();
                pose.head.yaw_pitch_roll().0
            };
            let still: Vec<f32> = (0..120).map(|_| at(0.0)).skip(30).collect();
            let step = still.windows(2).map(|v| (v[1] - v[0]).abs()).sum::<f32>() / 89.0;
            // A look to the side in half a second.
            let late = (0..15)
                .map(|i| i as f32 / 15.0 * 0.8)
                .map(|y| y - at(y))
                .fold(0.0, f32::max);
            let end = (0..8).map(|_| at(0.8)).last().unwrap();
            assert!(step <= strength * 0.2, "shakes {step}");
            assert!(late < 0.12 + strength * 3.0, "late {late}");
            assert!((end - 0.8).abs() < 0.03 + strength * 1.5, "end {end}");
        }
    }

    /// Reading glasses, a beard or little light leave a gap between closed lips.
    #[test]
    fn a_closed_mouth_with_a_gap_is_closed_and_talking_still_opens_it() {
        let mut f = FaceFilter::default();
        let mut mouth = |lips: f32, frames: usize| {
            let run = (0..frames).map(|_| f.update(&face(Quat::IDENTITY, AT, 0.26, lips), 0.033));
            run.last().flatten().unwrap().mouth
        };
        assert!(mouth(0.12, 60) < 0.03);
        assert!(mouth(0.6, 4) > 0.8);
        assert!(mouth(0.12, 6) < 0.05);
        // A mouth held open for a while stays open.
        assert!(mouth(0.6, 90) > 0.6);
    }

    #[test]
    fn expressions_are_measured_from_the_usual_face() {
        let mut f = FaceFilter::default();
        let mut show = |set: &[(Shape, f32)], frames: usize| {
            let mut l = face(Quat::IDENTITY, AT, 0.26, 0.0);
            // A stern person who looks down at the screen.
            for (shape, v) in [(Shape::BrowDownLeft, 0.3), (Shape::BrowDownRight, 0.3)] {
                l.shapes.0[shape as usize] = v;
            }
            l.shapes.0[Shape::LookDownLeft as usize] = 0.4;
            l.shapes.0[Shape::LookDownRight as usize] = 0.4;
            for (shape, v) in set {
                l.shapes.0[*shape as usize] = *v;
            }
            let run = (0..frames).map(|_| f.update(&l, 0.033));
            run.last().flatten().unwrap().expression
        };
        assert_eq!(show(&[], 60), Expression::default());
        let happy = show(&[(Shape::SmileLeft, 0.8), (Shape::SmileRight, 0.8)], 8);
        assert!(happy.smile > 0.7 && happy.brow_left == 0.0, "{happy:?}");
        let sad = show(&[(Shape::FrownLeft, 0.6), (Shape::FrownRight, 0.6)], 8);
        assert!(sad.smile < -0.6, "{sad:?}");
        let doubt = show(
            &[(Shape::BrowOuterUpLeft, 0.8), (Shape::BrowDownLeft, 0.0)],
            8,
        );
        assert!(
            doubt.brow_left > 0.6 && doubt.brow_right.abs() < 0.1,
            "{doubt:?}"
        );
        let aside = show(&[(Shape::LookOutLeft, 0.7), (Shape::LookInRight, 0.7)], 8);
        assert!(aside.look.x > 0.6 && aside.look.y.abs() < 0.2, "{aside:?}");
    }

    #[test]
    fn a_smile_from_the_start_is_a_smile() {
        let mut f = FaceFilter::default();
        let mut show = |smile: f32, frames: usize| {
            let mut l = face(Quat::IDENTITY, AT, 0.26, 0.0);
            l.shapes.0[Shape::SmileLeft as usize] = smile;
            l.shapes.0[Shape::SmileRight as usize] = smile;
            let run = (0..frames).map(|_| f.update(&l, 0.033));
            run.last().flatten().unwrap().expression.smile
        };
        assert!(show(0.9, 120) > 0.9);
        assert!(show(0.0, 15) > -0.3, "relaxed, not sad");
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
            shapes: Default::default(),
        };
        assert!(FaceFilter::default().update(&flat, 0.033).is_none());
    }
}
