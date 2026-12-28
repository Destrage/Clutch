//! The real models on a real picture (see `models/NOTICE.md`), moved, turned and covered.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use estream_core::Timestamp;
use estream_face::{FaceFilter, FaceTracker, FaceWorker, Frame, Landmarks, WorkerState};
use image::RgbImage;
use std::time::{Duration, Instant};

const W: u32 = 640;
const H: u32 = 480;
/// Middle of the face in the test picture, and about half its height.
const FACE: (f32, f32) = (184.0, 245.0);
const HALF: f32 = 75.0;
const GRAY: [u8; 3] = [90, 90, 90];

fn picture() -> RgbImage {
    image::load_from_memory(include_bytes!("data/face.jpg"))
        .unwrap()
        .to_rgb8()
}

/// The picture on a gray frame with its face at (`x`, `y`), scaled and turned (radians). `edit`
/// changes pixels, given the position relative to the face in the picture.
fn scene(
    pic: &RgbImage,
    (x, y): (f32, f32),
    scale: f32,
    angle: f32,
    edit: impl Fn(f32, f32, [u8; 3]) -> [u8; 3],
) -> Frame {
    let (s, c) = angle.sin_cos();
    let rgb = |px: u32, py: u32| {
        let (dx, dy) = ((px as f32 - x) / scale, (py as f32 - y) / scale);
        let (u, v) = (dx * c + dy * s, dy * c - dx * s);
        let (ix, iy) = ((FACE.0 + u).round(), (FACE.1 + v).round());
        let inside = ix >= 0.0 && iy >= 0.0;
        let p = pic.get_pixel_checked(ix.max(0.0) as u32, iy.max(0.0) as u32);
        edit(u, v, p.filter(|_| inside).map_or(GRAY, |p| p.0)).map(f32::from)
    };
    let mut data = Vec::new();
    for py in 0..H {
        for px in 0..W {
            let [r, g, b] = rgb(px, py);
            data.push((0.299 * r + 0.587 * g + 0.114 * b).round() as u8);
        }
    }
    for py in 0..H / 2 {
        for px in 0..W / 2 {
            let [r, g, b] = rgb(px * 2, py * 2);
            data.push((128.0 - 0.1687 * r - 0.3313 * g + 0.5 * b).round() as u8);
            data.push((128.0 + 0.5 * r - 0.4187 * g - 0.0813 * b).round() as u8);
        }
    }
    Frame {
        data,
        width: W,
        height: H,
        stride: W,
        bt709: false,
        full_range: true,
        time: Timestamp(0),
    }
}

fn plain(_: f32, _: f32, p: [u8; 3]) -> [u8; 3] {
    p
}

fn track(t: &mut FaceTracker, f: &Frame) -> Option<Landmarks> {
    t.track(&f.view().unwrap()).unwrap()
}

/// Where the nose tip is.
fn nose(l: &Landmarks) -> (f32, f32) {
    (l.points[1].x, l.points[1].y)
}

#[test]
fn a_face_is_found_and_followed_while_it_moves_and_turns() {
    let pic = picture();
    let mut t = FaceTracker::new().unwrap();
    let mut filter = FaceFilter::default();
    let first = track(&mut t, &scene(&pic, (300.0, 240.0), 1.3, 0.0, plain)).expect("a face");
    let (dx, dy) = (nose(&first).0 - 300.0, nose(&first).1 - 240.0);
    assert!(dx.abs() < 40.0 && dy.abs() < 40.0, "nose at {dx} {dy}");
    for i in 0..24 {
        let k = i as f32 / 23.0;
        let (at, angle) = ((300.0 + 120.0 * k, 240.0 - 40.0 * k), 0.5 * k);
        let l = track(&mut t, &scene(&pic, at, 1.3, angle, plain)).expect("still tracked");
        // The nose stays at the same spot of the turned picture.
        let (s, c) = angle.sin_cos();
        let want = (at.0 + dx * c - dy * s, at.1 + dx * s + dy * c);
        let off = (nose(&l).0 - want.0).hypot(nose(&l).1 - want.1);
        assert!(off < 5.0, "frame {i}: {off:.1} pixels off");
        let (yaw, pitch, roll) = filter.update(&l, 0.033).unwrap().head.yaw_pitch_roll();
        assert!(yaw.abs() < 0.3 && pitch.abs() < 0.4, "{yaw} {pitch}");
        // Clockwise in the picture is a negative tilt.
        if i == 23 {
            assert!((roll + 0.5).abs() < 0.15, "tilt {roll}");
        }
    }
}

#[test]
fn pictures_without_a_head_have_no_face() {
    let pic = picture();
    let mut t = FaceTracker::new().unwrap();
    let at = (300.0, 240.0);
    let open = scene(&pic, at, 1.3, 0.0, plain);
    let blocked = scene(&pic, at, 1.3, 0.0, |u, v, p| {
        if u.hypot(v) < HALF * 1.6 { GRAY } else { p }
    });
    let empty = scene(&pic, at, 1.3, 0.0, |_, _, _| GRAY);
    for hidden in [&blocked, &empty] {
        t.reset();
        assert!(track(&mut t, hidden).is_none());
        // Also when the face was just being tracked there, and it is found again afterwards.
        assert!(track(&mut t, &open).is_some());
        assert!(track(&mut t, hidden).is_none());
        assert!(track(&mut t, &open).is_some());
    }
}

/// The models may still see a head behind a hand. That is fine as long as they place it on the head,
/// where a mask covers it.
#[test]
fn a_covered_face_is_placed_on_the_head_or_not_at_all() {
    let pic = picture();
    let mut t = FaceTracker::new().unwrap();
    let at = (300.0, 240.0);
    for radius in [0.5, 0.8, 1.0, 1.2] {
        t.reset();
        assert!(track(&mut t, &scene(&pic, at, 1.3, 0.0, plain)).is_some());
        let covered = scene(&pic, at, 1.3, 0.0, |u, v, p| {
            if u.hypot(v) < HALF * radius { GRAY } else { p }
        });
        for i in 0..45 {
            if let Some(l) = track(&mut t, &covered) {
                let off = (nose(&l).0 - at.0).hypot(nose(&l).1 - at.1);
                assert!(
                    off < HALF * 1.3 * 0.7,
                    "radius {radius}, frame {i}: {off:.0} pixels off"
                );
            }
        }
    }
}

/// The case that would show a face: tracking stays behind on a head-like shape while the real face
/// is somewhere else in the picture.
#[test]
fn a_face_that_appears_elsewhere_is_never_missed() {
    let pic = picture();
    let mut t = FaceTracker::new().unwrap();
    // A gray disc on shoulders on the left, which the models take for a head; the real face moves.
    let disc = scene(&pic, (170.0, 240.0), 1.0, 0.0, |u, v, p| {
        if u.hypot(v) < HALF { GRAY } else { p }
    });
    let real = scene(&pic, (480.0, 240.0), 1.0, 0.0, plain);
    let mut both = disc.clone();
    for (i, (d, r)) in both.data.iter_mut().zip(&real.data).enumerate() {
        if i % W as usize >= 340 {
            *d = *r;
        }
    }
    for start in 0..12 {
        t.reset();
        for _ in 0..=start {
            track(&mut t, &scene(&pic, (170.0, 240.0), 1.0, 0.0, plain)).expect("a face");
        }
        for i in 0..12 {
            let l = track(&mut t, &both);
            let on_real = l.is_none_or(|l| (nose(&l).0 - 480.0).abs() < 50.0);
            assert!(
                on_real,
                "start {start}, frame {i}: the real face was left uncovered"
            );
        }
    }
}

#[test]
fn dim_light_still_works() {
    let pic = picture();
    let mut t = FaceTracker::new().unwrap();
    let dim = scene(&pic, (300.0, 240.0), 1.3, 0.0, |_, _, p| {
        p.map(|c| (c as f32 * 0.2) as u8)
    });
    assert!(track(&mut t, &dim).is_some());
}

#[test]
fn the_worker_returns_each_frame_with_its_own_face() {
    let pic = picture();
    let w = FaceWorker::spawn();
    let end = Instant::now() + Duration::from_secs(20);
    for (i, x) in [200.0, 420.0, 300.0].into_iter().enumerate() {
        let mut f = scene(&pic, (x, 240.0), 1.3, 0.0, plain);
        f.time = Timestamp(i as _);
        w.submit(f);
        let done = loop {
            if let Some(done) = w.take() {
                break done;
            }
            assert!(Instant::now() < end, "timed out: {:?}", w.state());
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(done.frame.time, Timestamp(i as _));
        let face = done.face.expect("a face");
        let off = face.landmarks.points[1].x - x;
        assert!(off.abs() < 40.0, "frame {i}: {off}");
        w.recycle(done.frame);
    }
    assert_eq!(w.state(), WorkerState::Running);
}

/// Prints the time per frame: `cargo test -p estream-face --release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn speed() {
    let pic = picture();
    let f = scene(&pic, (300.0, 240.0), 1.3, 0.0, plain);
    let mut t = FaceTracker::new().unwrap();
    for search in [false, true] {
        let mut ms: Vec<f32> = (0..320)
            .map(|_| {
                if search {
                    t.reset();
                }
                let start = Instant::now();
                assert!(track(&mut t, &f).is_some());
                start.elapsed().as_secs_f32() * 1e3
            })
            .skip(20)
            .collect();
        ms.sort_by(f32::total_cmp);
        println!(
            "searching {search}: median {:.2} ms, 99% {:.2} ms",
            ms[150], ms[297]
        );
    }
}

/// Camera noise: blotches of a few pixels that change every frame.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        // xorshift, summed to roughly a bell curve with a spread of 1.
        let mut one = || {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 - 0.5
        };
        (one() + one() + one()) * 2.0
    }

    /// `frame` with its light turned down to `light`, then noise of `level` brightness steps.
    fn over(&mut self, frame: &Frame, light: f32, level: f32) -> Frame {
        let mut f = frame.clone();
        let (w, h) = (W as usize, H as usize);
        let mut row = vec![0.0; w / 3 + 1];
        for y in 0..h {
            if y % 3 == 0 {
                row.fill_with(|| self.next() * level);
            }
            for x in 0..w {
                let p = &mut f.data[y * w + x];
                *p = (*p as f32 * light + row[x / 3] + self.next() * level * 0.5) as u8;
            }
        }
        for c in &mut f.data[w * h..] {
            *c = (128.0 + (*c as f32 - 128.0) * light + self.next() * level * 0.5) as u8;
        }
        f
    }
}

/// How much a value shakes: the spread of its change from one frame to the next.
fn shake(values: &[f32]) -> f32 {
    let steps = values.windows(2).map(|v| (v[1] - v[0]).powi(2));
    (steps.sum::<f32>() / (values.len() - 1) as f32).sqrt()
}

/// Prints how much a head that keeps still shakes, before and after steadying.
#[test]
#[ignore = "a measurement, not a check"]
fn steadiness() {
    let pic = picture();
    let mut still = scene(&pic, (300.0, 240.0), 1.3, 0.0, plain);
    let mut cases = vec![(1.0, 2.0), (0.4, 5.0), (0.2, 3.0), (0.12, 2.0)];
    // Another picture: its own light is part of the test.
    if let Some(path) = std::env::var_os("CLUTCH_FACE_PICTURE") {
        let pic = image::open(path).unwrap().to_rgb8();
        let middle = (
            FACE.0 + W as f32 / 2.0 - pic.width() as f32 / 2.0,
            FACE.1 + H as f32 / 2.0 - pic.height() as f32 / 2.0,
        );
        still = scene(&pic, middle, 1.0, 0.0, plain);
        cases = vec![(1.0, 0.0), (1.0, 1.0), (1.0, 2.0), (1.0, 4.0)];
    }
    let clean = track(&mut FaceTracker::new().unwrap(), &still).unwrap();
    println!(
        "light noise |        yaw°   pitch°    roll°   move%   size%   mouth    eyes   smile    brow   lookx   looky   off%"
    );
    for (light, level) in cases {
        let mut noise = Noise(77);
        let mut t = FaceTracker::new().unwrap();
        let mut filter = FaceFilter::default();
        let mut off = vec![];
        let (mut raw, mut steady, mut lost) = (vec![], vec![], 0);
        for _ in 0..90 {
            let Some(l) = track(&mut t, &noise.over(&still, light, level)) else {
                lost += 1;
                continue;
            };
            let apart = clean
                .points
                .iter()
                .zip(&l.points)
                .map(|(a, b)| a.distance(*b));
            off.push(apart.sum::<f32>() / clean.points.len() as f32 / 1.12);
            let list = |pose: estream_face::FacePose, to: &mut Vec<[f32; 11]>| {
                let (yaw, pitch, roll) = pose.head.yaw_pitch_roll();
                let d = f32::to_degrees;
                let span = pose.head.eye_span / 100.0;
                let at = pose.head.center.x / 1.12;
                to.push([
                    d(yaw),
                    d(pitch),
                    d(roll),
                    at,
                    span * 100.0,
                    pose.mouth,
                    pose.eye_left,
                    pose.expression.smile,
                    pose.expression.brow_left,
                    pose.expression.look.x,
                    pose.expression.look.y,
                ]);
            };
            list(FaceFilter::default().update(&l, 0.033).unwrap(), &mut raw);
            list(filter.update(&l, 0.033).unwrap(), &mut steady);
        }
        for (name, list) in [("found", &raw), ("shown", &steady)] {
            if list.len() < 20 {
                println!("{light:5} {level:5} | {name}: face lost in {lost} of 90");
                continue;
            }
            print!("{light:5} {level:5} | {name}");
            for k in 0..11 {
                let v: Vec<f32> = list[10..].iter().map(|p| p[k]).collect();
                print!(" {:7.3}", shake(&v));
            }
            print!(" {:6.2}", off.iter().sum::<f32>() / off.len() as f32);
            println!("  lost {lost}, mouth {:.2}", list.last().unwrap()[5]);
        }
    }
}

/// Prints the expression in a picture and after moving single landmarks.
#[test]
#[ignore = "a measurement, not a check"]
fn expressions() {
    let mut frame = scene(&picture(), (300.0, 240.0), 1.3, 0.0, plain);
    if let Some(path) = std::env::var_os("CLUTCH_FACE_PICTURE") {
        let pic = image::open(path).unwrap().to_rgb8();
        let middle = (
            FACE.0 + W as f32 / 2.0 - pic.width() as f32 / 2.0,
            FACE.1 + H as f32 / 2.0 - pic.height() as f32 / 2.0,
        );
        frame = scene(&pic, middle, 1.0, 0.0, plain);
    }
    let l = track(&mut FaceTracker::new().unwrap(), &frame).unwrap();
    for (i, v) in l.shapes.0.iter().enumerate() {
        print!("{i}:{v:.2} ");
    }
    println!();
}
