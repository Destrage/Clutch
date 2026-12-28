#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Draws every character in several poses into one picture:
//! `cargo run -p estream-avatar --example lineup -- out.png [id ...]`

use estream_avatar::{Avatar, BUILT_IN, Character, Look};
use estream_face::{FacePose, HeadPose};
use estream_gpu::{
    Compositor, GpuContext, GpuOptions, MODEL_OUTPUT_FORMAT, ModelRenderer, readback,
};
use glam::{EulerRot, Quat, Vec2};
use std::{path::Path, sync::Arc};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cell: u32 = if args.len() > 1 { 600 } else { 300 };
    let gpu = GpuContext::new_headless(&GpuOptions::default()).unwrap();
    let renderer = ModelRenderer::new(&gpu, &Compositor::new(&gpu).source_bindings());
    // Yaw, pitch, roll, eyes, mouth, smile, brows.
    let poses = [
        (0.0f32, 0.0f32, 0.0f32, 1.0, 0.0, 0.0, 0.0),
        (-0.3, 0.1, 0.05, 1.0, 0.0, 1.0, 0.0),
        (-0.55, 0.1, 0.05, 1.0, 0.8, 0.0, 1.0),
        (0.6, -0.15, -0.12, 0.0, 0.3, -1.0, -1.0),
    ];
    let chosen: Vec<_> = BUILT_IN
        .iter()
        .filter(|c| args.len() < 2 || args[1..].iter().any(|a| a == c.id))
        .collect();
    let per_row = 2usize.min(chosen.len());
    let (w, h) = (
        cell * (per_row * poses.len()) as u32,
        cell * chosen.len().div_ceil(per_row) as u32,
    );
    let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([58, 62, 74, 255]));
    for (i, built_in) in chosen.iter().enumerate() {
        let character = Arc::new(Character::new(&gpu, built_in.load().unwrap()));
        let mut avatar = Avatar::new(&gpu, renderer.clone(), character);
        for (j, (yaw, pitch, roll, eyes, mouth, smile, brows)) in poses.into_iter().enumerate() {
            let face = FacePose {
                head: HeadPose {
                    center: Vec2::new(0.5, 0.54) * cell as f32,
                    eye_span: cell as f32 * 0.2,
                    radius: 1.0,
                    rotation: Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
                },
                eye_left: eyes,
                eye_right: 1.0f32.min(eyes + mouth),
                mouth,
                smile,
                brows,
            };
            let out = gpu.create_render_texture("lineup", cell, cell, MODEL_OUTPUT_FORMAT);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            avatar.draw(
                &gpu,
                &mut encoder,
                &face,
                &Look::default(),
                None,
                &out.create_view(&Default::default()),
                Vec2::splat(cell as f32),
            );
            gpu.queue.submit([encoder.finish()]);
            let pixels = readback::read_texture(&gpu, &out).unwrap();
            let picture = image::RgbaImage::from_raw(cell, cell, pixels).unwrap();
            let x = ((i % per_row) * poses.len() + j) as u32 * cell;
            let y = (i / per_row) as u32 * cell;
            image::imageops::overlay(&mut sheet, &picture, x.into(), y.into());
        }
    }
    sheet.save(Path::new(&args[0])).unwrap();
}
