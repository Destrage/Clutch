use ort::{session::Session, value::Tensor};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let env = ort::init().with_telemetry(false).build().unwrap(); let dir = std::env::args().nth(1).unwrap();
    for th in [1usize, 2, 4] { for (f, n) in [("det", 128usize), ("lm", 256)] {
        let mut s = Session::builder(&env).unwrap().with_intra_threads(th).unwrap().commit_from_file(format!("{dir}/{f}.onnx")).unwrap();
        let data: Vec<f32> = (0..n * n * 3).map(|i| (i % 255) as f32 / 255.0).collect();
        let mut v = vec![];
        for i in 0..320 { let x = Tensor::from_array(([1usize, n, n, 3], data.clone())).unwrap(); let t = Instant::now(); s.run(ort::inputs![x]).unwrap(); if i >= 20 { v.push(t.elapsed().as_secs_f32() * 1e3); } }
        v.sort_by(f32::total_cmp);
        println!("ort {f} threads {th}: p50 {:.2} ms, p99 {:.2}", v[150], v[297]);
    } }
    Ok(())
}

