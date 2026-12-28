#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Headless pixel tests for the 3D model renderer.

use estream_gpu::{
    Compositor, GpuContext, GpuOptions, MODEL_OUTPUT_FORMAT, Material, MeshData, Model,
    ModelRenderer, ModelScene, ModelVertex, PartState, readback, upload_texture,
};
use glam::{Mat4, Vec3};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

const SIZE: u32 = 200;

/// The hardware and the software GPU, for one test at a time: several software devices drawing 3D at
/// once crash inside Windows' own software renderer (d3d10warp.dll 10.0.26100). The app opens one.
fn gpus() -> (MutexGuard<'static, ()>, Vec<GpuContext>) {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let software = GpuOptions {
        force_software: true,
        ..Default::default()
    };
    let found: Vec<_> = [GpuOptions::default(), software]
        .iter()
        .filter_map(|options| GpuContext::new_headless(options).ok())
        .collect();
    assert!(!found.is_empty(), "a GPU adapter (hardware or software)");
    (turn, found)
}

/// A ball of radius 1.
fn ball() -> MeshData {
    let (n, h) = (48u32, 24u32);
    let mut mesh = MeshData::default();
    for j in 0..=h {
        for i in 0..=n {
            let (a, b) = (
                i as f32 / n as f32 * std::f32::consts::TAU,
                j as f32 / h as f32 * std::f32::consts::PI,
            );
            let p = [b.sin() * a.sin(), b.cos(), b.sin() * a.cos()];
            mesh.vertices.push(ModelVertex {
                position: p,
                normal: p,
                uv: [p[0] * 0.5 + 0.5, p[1] * 0.5 + 0.5],
                lag: 0.0,
            });
            if i < n && j < h {
                let k = j * (n + 1) + i;
                mesh.indices
                    .extend([k, k + n + 1, k + 1, k + 1, k + n + 1, k + n + 2]);
            }
        }
    }
    mesh
}

/// Shows -2 to 2 in both directions, seen from +z.
fn view() -> (Mat4, Vec3) {
    let proj = glam::camera::rh::proj::directx::perspective(2.0 * 0.2f32.atan(), 1.0, 5.0, 15.0);
    let eye = Vec3::new(0.0, 0.0, 10.0);
    (proj * Mat4::from_translation(-eye), eye)
}

fn matte(color: [f32; 3]) -> Material {
    Material {
        color,
        rough: 0.8,
        ..Default::default()
    }
}

fn at(x: f32, z: f32, scale: f32, material: Material) -> PartState {
    PartState {
        bend: 0.0,
        hidden: false,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_scale(Vec3::splat(scale)),
        material,
    }
}

fn render(
    gpu: &GpuContext,
    states: &[PartState],
    back: Option<[u8; 4]>,
    rect: [f32; 4],
) -> Vec<u8> {
    let compositor = Compositor::new(gpu);
    let renderer = ModelRenderer::new(gpu, &compositor.source_bindings());
    let mut scene = ModelScene::new(gpu, renderer.clone());
    let model = Model::new(gpu, &renderer, &vec![ball(); states.len()], &[]);
    let back = back.map(|c| {
        let texture = upload_texture(gpu, "back", 1, 1, wgpu::TextureFormat::Rgba8UnormSrgb, &c);
        compositor.create_source_binding(gpu, &texture.create_view(&Default::default()))
    });
    let out = gpu.create_render_texture("out", SIZE, SIZE, MODEL_OUTPUT_FORMAT);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let pixels = SIZE as f32 * rect[2];
    scene.draw(gpu, &mut encoder, &model, states, view(), pixels);
    let target = out.create_view(&Default::default());
    scene.place(gpu, &mut encoder, back.as_ref(), rect, &target);
    gpu.queue.submit([encoder.finish()]);
    readback::read_texture(gpu, &out).unwrap()
}

fn pixel(bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE + x) * 4) as usize;
    bytes[i..i + 4].try_into().unwrap()
}

const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[test]
fn opaque_on_transparent_with_clean_antialiased_edges() {
    let (_turn, gpus) = gpus();
    for gpu in gpus {
        let white = matte([0.9; 3]);
        let px = render(&gpu, &[at(0.0, 0.0, 1.0, white)], None, FULL);
        assert_eq!(pixel(&px, 3, 3), [0; 4]);
        assert_eq!(pixel(&px, 100, 100)[3], 255);
        let (mut soft, mut inside) = (0, 0);
        for p in px.chunks(4) {
            inside += u32::from(p[3] == 255);
            if p[3] > 0 && p[3] < 255 {
                soft += 1;
                // Straight alpha: edge pixels keep the ball's color instead of darkening.
                assert!(p[0] > 90, "dark fringe {p:?}");
            }
        }
        assert!(soft > 100, "{soft} soft edge pixels");
        // A ball of radius 50 pixels.
        assert!((7600..8200).contains(&inside), "{inside} covered pixels");
    }
}

#[test]
fn nearer_parts_hide_farther_ones_in_any_order() {
    let (_turn, gpus) = gpus();
    for gpu in gpus {
        let red = at(0.0, 1.0, 0.5, matte([0.8, 0.0, 0.0]));
        let blue = at(0.0, -1.0, 0.8, matte([0.0, 0.0, 0.8]));
        for states in [[red, blue], [blue, red]] {
            let px = render(&gpu, &states, None, FULL);
            let [r, _, b, _] = pixel(&px, 100, 100);
            assert!(r > b + 60, "red in front: {r} {b}");
        }
    }
}

#[test]
fn placed_over_a_picture_only_where_asked() {
    let (_turn, gpus) = gpus();
    for gpu in gpus {
        let back = [10, 200, 90, 255];
        let states = [at(0.0, 0.0, 1.0, matte([0.8, 0.0, 0.0]))];
        let px = render(&gpu, &states, Some(back), [0.5, 0.0, 0.5, 0.5]);
        for (x, y) in [(2, 2), (50, 50), (150, 150), (103, 3)] {
            let p = pixel(&px, x, y);
            let same = p.iter().zip(back).all(|(a, b)| a.abs_diff(b) <= 1);
            assert!(same, "background changed at {x},{y}: {p:?}");
        }
        let p = pixel(&px, 150, 50);
        assert!(p[0] > 100 && p[1] < 90 && p[3] == 255, "covered: {p:?}");
    }
}

/// Set `ESTREAM_BLESS=1` to (re)generate the reference image.
#[test]
fn golden_materials() {
    let gold = Material {
        color: [0.8, 0.5, 0.12],
        metal: 1.0,
        rough: 0.25,
        ..Default::default()
    };
    let paint = Material {
        color: [0.7, 0.02, 0.03],
        rough: 0.3,
        coat: 1.0,
        ..Default::default()
    };
    let glow = Material {
        color: [0.05; 3],
        glow: [0.1, 0.8, 1.0],
        ..Default::default()
    };
    let states = [
        at(-1.2, 0.0, 0.55, gold),
        at(0.0, 0.0, 0.55, paint),
        at(1.2, 0.0, 0.55, glow),
    ];
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/materials.png");
    let (_turn, gpus) = gpus();
    for gpu in gpus {
        let px = render(&gpu, &states, None, FULL);
        if std::env::var_os("ESTREAM_BLESS").is_some() {
            readback::save_png(&golden, SIZE, SIZE, &px).unwrap();
        }
        let (w, h, expected) = readback::load_png(&golden).expect("the reference image");
        assert_eq!((w, h), (SIZE, SIZE));
        let differs = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 6);
        let wrong = px.chunks(4).zip(expected.chunks(4)).filter(differs).count();
        // Rasterizers place a few edge samples differently.
        if wrong > 150 {
            let actual = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/output/materials.actual.png");
            readback::save_png(&actual, w, h, &px).unwrap();
            panic!(
                "{wrong} pixels differ; actual written to {}",
                actual.display()
            );
        }
    }
}
