//! Face tracking spike: MediaPipe BlazeFace + Face Mesh V2 (ONNX) on tract, one thread.
//! face-spike still  <models> <image> <out.png>
//! face-spike video  <models> <w> <h> <out prefix>   (raw rgb24 frames on stdin)
use std::{io::Read, time::Instant};
use image::{Rgb, RgbImage};
use tract_hir::prelude::*;
type P = [f32; 3];
type Plan = Box<dyn Fn(Tensor) -> anyhow::Result<TVec<TValue>>>;

fn load(path: &str, n: usize) -> anyhow::Result<Plan> {
    let t = Instant::now();
    let m = tract_onnx::onnx().model_for_path(path)?
        .with_input_fact(0, f32::fact([1, n, n, 3]).into())?
        .into_optimized()?.into_runnable()?;
    println!("loaded {path} in {:?}", t.elapsed());
    Ok(Box::new(move |x| Ok(m.run(tvec!(x.into_tvalue()))?)))
}
#[derive(Clone, Copy, Debug)]
struct Roi { cx: f32, cy: f32, size: f32, rot: f32 }
/// Samples `roi` into an n x n tensor (bilinear, black outside), value = v*scale+bias.
fn crop(img: &RgbImage, r: Roi, n: usize, scale: f32, bias: f32) -> Tensor {
    let (s, c) = r.rot.sin_cos();
    let (w, h) = (img.width() as i32, img.height() as i32);
    let raw = img.as_raw();
    let mut out = Vec::with_capacity(n * n * 3);
    for y in 0..n { for x in 0..n {
        let u = ((x as f32 + 0.5) / n as f32 - 0.5) * r.size;
        let v = ((y as f32 + 0.5) / n as f32 - 0.5) * r.size;
        let (px, py) = (r.cx + u * c - v * s - 0.5, r.cy + u * s + v * c - 0.5);
        let (x0, y0) = (px.floor() as i32, py.floor() as i32);
        let (fx, fy) = (px - x0 as f32, py - y0 as f32);
        for ch in 0..3 {
            let g = |x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { 0.0 } else { raw[((y * w + x) * 3 + ch) as usize] as f32 / 255.0 };
            let v = (g(x0, y0) * (1.0 - fx) + g(x0 + 1, y0) * fx) * (1.0 - fy) + (g(x0, y0 + 1) * (1.0 - fx) + g(x0 + 1, y0 + 1) * fx) * fy;
            out.push(v * scale + bias);
        }
    }}
    Tensor::from_shape(&[1, n, n, 3], &out).unwrap()
}
fn floats(t: &TValue) -> Vec<f32> { t.to_plain_array_view::<f32>().unwrap().iter().copied().collect() }
fn sig(x: f32) -> f32 { 1.0 / (1.0 + (-x.clamp(-80.0, 80.0)).exp()) }

fn detect(det: &Plan, img: &RgbImage) -> anyhow::Result<Option<(f32, Roi)>> {
    let full = Roi { cx: img.width() as f32 / 2.0, cy: img.height() as f32 / 2.0, size: img.width().max(img.height()) as f32, rot: 0.0 };
    let out = det(crop(img, full, 128, 2.0, -1.0))?;
    let (a, b) = (floats(&out[0]), floats(&out[1]));
    let (reg, cls) = if a.len() > b.len() { (a, b) } else { (b, a) };
    let (i, s) = cls.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    if sig(s) < 0.5 { return Ok(None); }
    let (ax, ay) = if i < 512 { let c = i / 2; ((c % 16) as f32 + 0.5, (c / 16) as f32 + 0.5) } else { let c = (i - 512) / 6; (((c % 8) as f32 + 0.5) * 2.0, ((c / 8) as f32 + 0.5) * 2.0) };
    let r = &reg[i * 16..i * 16 + 16];
    let k = full.size / 128.0;
    let at = |j: usize| ((r[j] + ax * 8.0 - 64.0) * k + full.cx, (r[j + 1] + ay * 8.0 - 64.0) * k + full.cy);
    let (c, e0, e1) = (at(0), at(4), at(6));
    Ok(Some((sig(s), Roi { cx: c.0, cy: c.1, size: r[2].max(r[3]) * k * 1.5, rot: (e1.1 - e0.1).atan2(e1.0 - e0.0) })))
}
/// Landmarks in image pixels, and the presence score.
fn mesh(lm: &Plan, img: &RgbImage, r: Roi) -> anyhow::Result<(f32, Vec<P>)> {
    let out = lm(crop(img, r, 256, 1.0, 0.0))?;
    let all: Vec<Vec<f32>> = out.iter().map(floats).collect();
    let pts = all.iter().find(|v| v.len() == 1434).expect("landmarks");
    let score = all.iter().find(|v| v.len() == 1).map(|v| v[0]).unwrap_or(0.0);
    let score = if (0.0..=1.0).contains(&score) { score } else { sig(score) };
    let (s, c) = r.rot.sin_cos();
    let k = r.size / 256.0;
    Ok((score, pts.chunks(3).map(|p| { let (u, v) = ((p[0] - 128.0) * k, (p[1] - 128.0) * k); [r.cx + u * c - v * s, r.cy + u * s + v * c, p[2] * k] }).collect()))
}
fn roi_of(p: &[P]) -> Roi {
    let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in p { for i in 0..2 { a[i] = a[i].min(q[i]); b[i] = b[i].max(q[i]); } }
    Roi { cx: (a[0] + b[0]) / 2.0, cy: (a[1] + b[1]) / 2.0, size: (b[0] - a[0]).max(b[1] - a[1]) * 1.5, rot: (p[263][1] - p[33][1]).atan2(p[263][0] - p[33][0]) }
}
fn d(a: P, b: P) -> f32 { ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() }
struct Pose { yaw: f32, pitch: f32, roll: f32, eyes: f32, mouth: f32 }
fn pose(p: &[P]) -> Pose {
    let n = |a: P, b: P| { let l = d(a, b); [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l] };
    let (x, y) = (n(p[33], p[263]), n(p[10], p[152]));
    Pose { yaw: x[2].atan2((x[0] * x[0] + x[1] * x[1]).sqrt()).to_degrees(), pitch: y[2].atan2(y[1]).to_degrees(), roll: x[1].atan2(x[0]).to_degrees(),
        eyes: (d(p[159], p[145]) / d(p[33], p[133]) + d(p[386], p[374]) / d(p[263], p[362])) / 2.0, mouth: d(p[13], p[14]) / d(p[78], p[308]) }
}
fn draw(img: &RgbImage, p: &[P]) -> RgbImage {
    let mut o = img.clone();
    for q in p { let (x, y) = (q[0] as i32, q[1] as i32); for dy in 0..2 { for dx in 0..2 { if x + dx >= 0 && y + dy >= 0 && x + dx < o.width() as i32 && y + dy < o.height() as i32 { o.put_pixel((x + dx) as u32, (y + dy) as u32, Rgb([0, 255, 80])); } } } }
    o
}
fn stats(name: &str, mut v: Vec<f32>) { if v.is_empty() { return; } v.sort_by(f32::total_cmp); println!("{name}: mean {:.2} ms, p50 {:.2}, p99 {:.2}, max {:.2} (n={})", v.iter().sum::<f32>() / v.len() as f32, v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1], v.len()); }
fn ms(t: Instant) -> f32 { t.elapsed().as_secs_f32() * 1e3 }

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    if let Some(n) = std::env::var("THREADS").ok().and_then(|v| v.parse().ok()) { tract_linalg::multithread::set_default_executor(tract_linalg::multithread::Executor::multithread(n)); println!("threads {n}"); }
    let det = load(&format!("{}/det.onnx", a[2]), 128)?;
    let lm = load(&format!("{}/lm.onnx", a[2]), 256)?;
    if a[1] == "still" {
        let img = image::open(&a[3])?.to_rgb8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let base = detect(&det, &img)?;
        println!("detect: {base:?}");
        let (_, r) = base.expect("a face");
        let (s, p) = mesh(&lm, &img, r)?;
        let q = pose(&p);
        println!("presence {s:.3} yaw {:.1} pitch {:.1} roll {:.1} eyes {:.2} mouth {:.2}", q.yaw, q.pitch, q.roll, q.eyes, q.mouth);
        draw(&img, &p).save(&a[4])?;
        // Changed pictures: landmarks compared with the clean ones, relative to eye distance.
        let eye = d(p[33], p[263]);
        let report = |name: &str, v: RgbImage| -> anyhow::Result<()> {
            match detect(&det, &v)? {
                None => println!("{name}: no face detected"),
                Some((ds, r)) => { let (s, m) = mesh(&lm, &v, r)?; let e = m.iter().zip(&p).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()).sum::<f32>() / 478.0 / eye; println!("{name}: detect {ds:.2} presence {s:.3} shift {:.1}% of eye distance", e * 100.0) }
            }
            Ok(())
        };
        let map = |f: &dyn Fn(i32, i32, Rgb<u8>) -> Rgb<u8>| { let mut o = img.clone(); for (x, y, c) in o.enumerate_pixels_mut() { *c = f(x as i32, y as i32, *c); } o };
        for k in [0.4f32, 0.15, 0.06] { report(&format!("dim x{k}"), map(&|_, _, c| Rgb(c.0.map(|v| (v as f32 * k) as u8))))?; }
        report("mouth covered", map(&|x, y, c| if y as f32 > p[2][1] && ((x as f32 - p[13][0]).abs()) < eye { Rgb([200, 160, 140]) } else { c }))?;
        report("left half covered", map(&|x, _, c| if (x as f32) < p[1][0] { Rgb([200, 160, 140]) } else { c }))?;
        report("eyes covered (dark glasses)", map(&|x, y, c| if (y as f32 - p[159][1]).abs() < eye * 0.22 && (x as f32 - p[1][0]).abs() < eye * 0.75 { Rgb([15, 15, 15]) } else { c }))?;
        report("whole face covered", map(&|x, y, c| if ((x as f32 - r.cx).powi(2) + (y as f32 - r.cy).powi(2)).sqrt() < r.size * 0.5 { Rgb([90, 90, 90]) } else { c }))?;
        let (s0, _) = mesh(&lm, &map(&|x, y, _| Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 90])), r)?;
        println!("presence with no face in the crop: {s0:.3}");
        let (mut td, mut tl) = (vec![], vec![]);
        for i in 0..320 { let t = Instant::now(); detect(&det, &img)?; let x = ms(t); let t = Instant::now(); mesh(&lm, &img, r)?; let y = ms(t); if i >= 20 { td.push(x); tl.push(y); } }
        stats("detect", td); stats("landmarks", tl);
        return Ok(());
    }
    let (w, h): (u32, u32) = (a[3].parse()?, a[4].parse()?);
    let (mut roi, mut n, mut lost, mut redetect) = (None::<Roi>, 0, 0, 0);
    let (mut times, mut poses) = (vec![], vec![]);
    let mut buf = vec![0u8; (w * h * 3) as usize];
    let mut inp = std::io::stdin().lock();
    while inp.read_exact(&mut buf).is_ok() {
        let img = RgbImage::from_raw(w, h, buf.clone()).unwrap();
        let t = Instant::now();
        let mut found = None;
        if let Some(r) = roi { let (s, p) = mesh(&lm, &img, r)?; if s > 0.5 { found = Some(p); } }
        if found.is_none() { redetect += 1; if let Some((_, r)) = detect(&det, &img)? { let (s, p) = mesh(&lm, &img, r)?; if s > 0.5 { found = Some(p); } } }
        times.push(ms(t));
        roi = found.as_deref().map(roi_of);
        if n % 45 == 0 { draw(&img, found.as_deref().unwrap_or(&[])).save(format!("{}_{n:04}.png", a[5]))?; }
        match &found { Some(p) => poses.push(pose(p)), None => lost += 1 }
        n += 1;
    }
    println!("{n} frames, {lost} without a face, {redetect} detector runs");
    stats("tracking per frame", times);
    let rng = |f: &dyn Fn(&Pose) -> f32| { let mut v: Vec<f32> = poses.iter().map(f).collect(); v.sort_by(f32::total_cmp); if v.is_empty() { (0., 0., 0.) } else { (v[0], v[v.len() / 2], v[v.len() - 1]) } };
    println!("min/median/max yaw {:.1?} pitch {:.1?} roll {:.1?} eyes {:.2?} mouth {:.2?}", rng(&|p| p.yaw), rng(&|p| p.pitch), rng(&|p| p.roll), rng(&|p| p.eyes), rng(&|p| p.mouth));
    Ok(())
}
