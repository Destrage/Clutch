#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A mask must hide the whole tracked face. Uses a real face (`estream-face/models/NOTICE.md`) and
//! turns its landmarks in 3D.

use estream_avatar::{
    Avatar, BUILT_IN, Character, CharacterData, Look, Pick, Recipe, Role, Slot, Style,
};
use estream_core::Timestamp;
use estream_face::{Face, FaceFilter, FacePose, FaceTracker, Frame, Landmarks};
use estream_gpu::{
    Compositor, GpuContext, GpuOptions, MODEL_OUTPUT_FORMAT, ModelRenderer, readback,
};
use glam::{EulerRot, Quat, Vec2, Vec3};
use std::sync::Arc;

const SIZE: u32 = 360;

fn gpu() -> GpuContext {
    GpuContext::new_headless(&GpuOptions::default())
        .or_else(|_| {
            GpuContext::new_headless(&GpuOptions {
                force_software: true,
                ..Default::default()
            })
        })
        .expect("a GPU adapter (hardware or software)")
}

fn real_face() -> Vec<Vec3> {
    let picture =
        image::load_from_memory(include_bytes!("../../estream-face/tests/data/face.jpg")).unwrap();
    let gray = picture.to_luma8();
    let (width, height) = (gray.width() & !1, gray.height() & !1);
    let mut data: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| gray.get_pixel(x, y).0[0])
        .collect();
    data.resize((width * height * 3 / 2) as usize, 128);
    let frame = Frame {
        data,
        width,
        height,
        stride: width,
        bt709: false,
        full_range: true,
        time: Timestamp(0),
    };
    let mut tracker = FaceTracker::new().unwrap();
    let face = tracker.track(&frame.view().unwrap()).unwrap();
    face.expect("a face in the picture").points
}

/// The face turned and moved to the middle of the picture, with its pose. `talk` drops the chin.
fn turned(
    points: &[Vec3],
    (yaw, pitch, roll): (f32, f32, f32),
    talk: f32,
    lag: f32,
) -> (Vec<Vec3>, FacePose) {
    let middle = points.iter().sum::<Vec3>() / points.len() as f32;
    let turn = Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll);
    let place = |p: &Vec3| {
        let mut p = (*p - middle) * 0.9;
        p.y += p.y.max(0.0) * talk * 0.25;
        turn * p + Vec3::new(SIZE as f32 / 2.0, SIZE as f32 / 2.0, 0.0)
    };
    let points: Vec<_> = points.iter().map(place).collect();
    let landmarks = Landmarks {
        points,
        presence: 1.0,
        shapes: Default::default(),
    };
    let mut pose = FaceFilter::default().update(&landmarks, 0.03).unwrap();
    if lag > 0.0 {
        // The steadied pose trails behind a quick move and turn.
        pose.head.center += Vec2::new(0.35, -0.2) * pose.head.eye_span * lag;
        pose.head.rotation *= Quat::from_rotation_y(0.4 * lag);
        pose.head.eye_span *= 1.0 - 0.15 * lag;
    }
    let pose = Face {
        pose,
        landmarks: landmarks.clone(),
    }
    .covering_pose();
    (landmarks.points, pose)
}

#[test]
fn every_character_covers_the_face_at_every_turn_and_size() {
    let gpu = gpu();
    let renderer = ModelRenderer::new(&gpu, &Compositor::new(&gpu).source_bindings());
    let points = real_face();
    let mut poses = Vec::new();
    for yaw in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        for pitch in [-0.5, 0.0, 0.5] {
            for (roll, talk, lag) in [(0.0, 0.0, 0.0), (0.4, 1.0, 0.0), (0.0, 0.0, 1.0)] {
                poses.push((yaw, pitch, roll, talk, lag));
            }
        }
    }
    let mut shown = Vec::new();
    let out = gpu.create_render_texture("cover", SIZE, SIZE, MODEL_OUTPUT_FORMAT);
    let view = out.create_view(&Default::default());
    let mut all: Vec<(&str, CharacterData)> =
        BUILT_IN.iter().map(|c| (c.id, c.load().unwrap())).collect();
    // Made from parts: every head, with nothing else that hides anything.
    for head in Slot::Head.choices() {
        let mut recipe = Recipe {
            hat: Pick::default(),
            ..Default::default()
        };
        recipe.head.part = head.id.into();
        all.push((head.id, recipe.build().unwrap()));
    }
    for (id, data) in all {
        let character = Arc::new(Character::new(&gpu, &renderer, data));
        let mut avatar = Avatar::new(&gpu, renderer.clone(), character);
        let mut worst = (0, (0.0, 0.0, 0.0, 0.0, 0.0));
        for pose in &poses {
            let (yaw, pitch, roll, talk, lag) = *pose;
            let (points, face) = turned(&points, (yaw, pitch, roll), talk, lag);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            // The smallest size: covering the face comes first.
            let look = Look {
                size: 0.1,
                color: None,
            };
            let size = Vec2::splat(SIZE as f32);
            avatar.draw(&gpu, &mut encoder, &face, &look, None, &view, size);
            gpu.queue.submit([encoder.finish()]);
            let pixels = readback::read_texture(&gpu, &out).unwrap();
            let bare = |p: &&Vec3| {
                let (x, y) = (p.x as u32, p.y as u32);
                pixels[((y * SIZE + x) * 4 + 3) as usize] < 255
            };
            let count = points.iter().filter(bare).count();
            if count > worst.0 {
                worst = (count, *pose);
            }
        }
        if worst.0 > 0 {
            shown.push(format!("{}: {} points at {:?}", id, worst.0, worst.1));
        }
    }
    let (_, face) = turned(&points, (0.0, 0.0, 0.0), 0.0, 0.0);
    let ratio = face.head.radius / face.head.eye_span;
    let (_, face) = turned(&points, (0.0, 0.0, 0.0), 1.0, 0.0);
    let open = face.head.radius / face.head.eye_span;
    println!("face radius per eye span: {ratio:.2}, chin dropped {open:.2}");
    assert!(shown.is_empty(), "face showing:\n{}", shown.join("\n"));
}

#[test]
fn built_in_characters_load_and_react() {
    for c in BUILT_IN {
        let data = c.load().unwrap();
        assert!(data.radius() < 3.0, "{}", c.id);
        assert!(data.parts.iter().any(|p| p.main), "{}: main color", c.id);
        assert!(
            data.parts
                .iter()
                .any(|p| p.role != estream_avatar::Role::Body),
            "{}: nothing moves",
            c.id
        );
        assert!(estream_avatar::BuiltIn::find(c.id).is_some_and(|f| f.name == c.name));
    }
}

#[test]
fn every_part_can_be_chosen_and_colored() {
    for slot in Slot::ALL {
        assert!(slot.choices().count() >= 6, "{slot:?}");
        for choice in slot.choices() {
            let mut recipe = Recipe::default();
            *recipe.pick_mut(slot) = Pick {
                part: choice.id.into(),
                color: Some([255, 0, 0]),
            };
            assert_eq!(recipe.choice(slot).unwrap().id, choice.id);
            let data = recipe.build().unwrap();
            assert!(data.radius() < 3.0, "{}", choice.id);
            let red = |p: &estream_avatar::Part| p.material.color == [1.0, 0.0, 0.0];
            let has_color = slot != Slot::Mouth;
            assert_eq!(data.parts.iter().any(red), has_color, "{}", choice.id);
            assert!(data.parts.iter().any(|p| p.main), "{}", choice.id);
        }
    }
    // Parts from a newer version: something is shown, and no hat rather than a wrong one.
    let mut recipe = Recipe::default();
    recipe.head.part = "head_future".into();
    recipe.hat.part = "hat_future".into();
    assert_eq!(recipe.choice(Slot::Head).unwrap().id, "head_round");
    assert!(recipe.choice(Slot::Hat).is_none());
}

#[test]
fn broken_files_are_refused() {
    use estream_avatar::CharacterData;
    assert!(CharacterData::from_glb(&[]).is_err());
    assert!(CharacterData::from_glb(b"glTF not really").is_err());
}

#[test]
fn drawn_eyes_close_to_a_line_and_the_color_changes_its_shadow_too() {
    let gpu = gpu();
    let renderer = ModelRenderer::new(&gpu, &Compositor::new(&gpu).source_bindings());
    let (_, mut face) = turned(&real_face(), (0.0, 0.0, 0.0), 0.0, 0.0);
    face.head.rotation = Quat::IDENTITY;
    let out = gpu.create_render_texture("eyes", SIZE, SIZE, MODEL_OUTPUT_FORMAT);
    let view = out.create_view(&Default::default());
    let anime = BUILT_IN.iter().filter(|c| c.style == Style::Anime);
    assert_eq!(anime.clone().count(), 4);
    for c in anime {
        let data = c.load().unwrap();
        let iris = data.parts.iter().filter(|p| p.role == Role::IrisLeft);
        let iris: Vec<[u8; 3]> = iris
            .map(|p| p.material.color.map(|v| (srgb(v) * 255.0).round() as u8))
            .collect();
        assert!(!iris.is_empty(), "{}", c.id);
        let character = Arc::new(Character::new(&gpu, &renderer, data));
        let mut avatar = Avatar::new(&gpu, renderer.clone(), character);
        let mut draw = |open: f32, color| {
            (face.eye_left, face.eye_right) = (open, open);
            let look = Look { size: 1.0, color };
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let size = Vec2::splat(SIZE as f32);
            avatar.draw(&gpu, &mut encoder, &face, &look, None, &view, size);
            gpu.queue.submit([encoder.finish()]);
            readback::read_texture(&gpu, &out).unwrap()
        };
        let colored = |pixels: &[u8]| {
            let near = |p: &[u8]| {
                iris.iter()
                    .any(|c| (0..3).all(|i| p[i].abs_diff(c[i]) < 6) && p[3] == 255)
            };
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| near(*p))
                .count()
        };
        let (open, shut) = (colored(&draw(1.0, None)), colored(&draw(0.1, None)));
        assert!(open > 100, "{}: iris in {open} pixels", c.id);
        assert!(shut * 20 < open, "{}: {shut} of {open} left", c.id);
        // Green hair has green shadows: nothing of the old color stays behind.
        let green = draw(1.0, Some([0.0, 0.5, 0.0]));
        let hair = green
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[1] > 60 && p[0] < 5 && p[2] < 5 && p[3] == 255);
        let count = hair.count();
        assert!(count > 2000, "{}: {count} green pixels", c.id);
    }
}

fn srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

#[test]
fn close_hats_reach_over_the_long_head() {
    for hat in ["hat_cap", "hat_headphones", "hat_mohawk"] {
        for head in Slot::Head.choices() {
            let mut recipe = Recipe::default();
            recipe.head.part = head.id.into();
            let top = |recipe: &Recipe| {
                let parts = recipe.build().unwrap().parts;
                let points = parts.iter().flat_map(|p| {
                    let at = |v: &estream_gpu::ModelVertex| {
                        p.place.transform_point3(Vec3::from(v.position))
                    };
                    p.mesh.vertices.iter().map(at)
                });
                // Over the middle of the head.
                points
                    .filter(|p| p.x.abs() < 0.2 && p.z.abs() < 0.2)
                    .map(|p| p.y)
                    .fold(0.0, f32::max)
            };
            recipe.hat = Pick::default();
            let bare = top(&recipe);
            recipe.hat.part = hat.into();
            assert!(top(&recipe) > bare + 0.02, "{hat} on {}", head.id);
        }
    }
}
