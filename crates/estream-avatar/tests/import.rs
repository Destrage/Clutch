#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Importing models. The files are made here, so nobody's avatar is part of the tests.

use estream_avatar::{
    Avatar, Character, CharacterData, CharacterError, Details, Look, Move, Placement, import,
};
use estream_face::{Expression, FacePose, HeadPose};
use estream_gpu::{
    Compositor, GpuContext, GpuOptions, MODEL_OUTPUT_FORMAT, ModelRenderer, readback,
};
use glam::{EulerRot, Quat, Vec2, Vec3};
use serde_json::{Value, json};
use std::sync::Arc;

/// A GLB file from its two parts.
fn glb(json: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = serde_json::to_vec(json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    for (kind, data) in [(0x4E4F_534Au32, &text), (0x004E_4942, &bin)] {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(data);
    }
    out
}

/// Collects numbers for a file.
#[derive(Default)]
struct Data {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Data {
    fn add(&mut self, bytes: Vec<u8>, count: usize, kind: &str, component: u32) -> usize {
        self.views
            .push(json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len() }));
        self.bin.extend(bytes);
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.accessors.push(json!({
            "bufferView": self.views.len() - 1, "componentType": component,
            "count": count, "type": kind,
        }));
        self.accessors.len() - 1
    }

    fn points(&mut self, points: &[Vec3]) -> usize {
        let bytes = points
            .iter()
            .flat_map(|p| p.to_array())
            .flat_map(f32::to_le_bytes);
        self.add(bytes.collect(), points.len(), "VEC3", 5126)
    }

    fn indices(&mut self, indices: &[u32]) -> usize {
        let bytes = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        self.add(bytes, indices.len(), "SCALAR", 5125)
    }
}

/// A box with its middle at `at`.
fn cube(at: Vec3, half: Vec3) -> (Vec<Vec3>, Vec<u32>) {
    let corner = |i: u32| {
        let side = |bit: u32| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
        at + half * Vec3::new(side(0), side(1), side(2))
    };
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let indices = faces
        .iter()
        .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]);
    ((0..8).map(corner).collect(), indices.collect())
}

/// A person of boxes, 1.7 m tall, looking to +z (VRM 1.0) or -z (VRM 0.x): a head with lids, a
/// mouth and eyes, a body, and arms held out.
fn person(old: bool) -> (Value, Vec<u8>) {
    let front = if old { -1.0 } else { 1.0 };
    let left = front;
    let mut d = Data::default();
    let mut meshes = Vec::new();
    let mut add = |d: &mut Data, name: &str, at: Vec3, half: Vec3, targets: &[(&str, Vec3)]| {
        let (points, indices) = cube(at, half);
        let shapes: Vec<Value> = targets
            .iter()
            .map(|(_, by)| json!({ "POSITION": d.points(&vec![*by; points.len()]) }))
            .collect();
        let names: Vec<&str> = targets.iter().map(|t| t.0).collect();
        meshes.push(json!({
            "name": name,
            "primitives": [{
                "attributes": { "POSITION": d.points(&points) },
                "indices": d.indices(&indices),
                "targets": shapes,
            }],
            "extras": { "targetNames": names },
        }));
    };
    let down = Vec3::new(0.0, -0.01, 0.0);
    add(&mut d, "head", Vec3::ZERO, Vec3::splat(0.1), &[]);
    for side in [1.0, -1.0] {
        let at = Vec3::new(0.04 * side * left, 0.02, 0.1 * front);
        add(&mut d, "lid", at, Vec3::splat(0.015), &[("shut", down)]);
    }
    let lips = Vec3::new(0.0, -0.05, 0.1 * front);
    add(
        &mut d,
        "mouth",
        lips,
        Vec3::splat(0.02),
        &[("talk", down * 2.0)],
    );
    add(&mut d, "body", Vec3::ZERO, Vec3::new(0.15, 0.3, 0.1), &[]);
    let arm = Vec3::new(0.15 * left, 0.0, 0.0);
    add(&mut d, "arm", arm, Vec3::new(0.15, 0.03, 0.03), &[]);
    let nodes = json!([
        { "name": "hips", "translation": [0, 1.0, 0], "children": [1, 7, 8] },
        { "name": "neck bone", "translation": [0, 0.35, 0], "children": [2] },
        { "name": "head bone", "translation": [0, 0.05, 0], "children": [3, 4, 5, 6] },
        { "mesh": 0, "translation": [0, 0.1, 0] },
        { "mesh": 1, "translation": [0, 0.1, 0] },
        { "mesh": 2, "translation": [0, 0.1, 0] },
        { "mesh": 3, "translation": [0, 0.1, 0] },
        { "mesh": 4 },
        { "translation": [0.16 * left, 0.25, 0], "mesh": 5, "children": [9] },
        { "translation": [0.15 * left, 0, 0] },
    ]);
    let (shut, open) = ([1, 2], 3);
    let vrm = if old {
        let group = |name: &str, mesh: usize| json!({ "presetName": name, "binds": [{ "mesh": mesh, "index": 0, "weight": 100 }] });
        json!({ "VRM": {
            "meta": {
                "title": "Boxy", "author": "Someone", "allowedUserName": "OnlyAuthor",
                "commercialUssageName": "Disallow", "licenseName": "CC_BY",
            },
            "humanoid": { "humanBones": [
                { "bone": "neck", "node": 1 }, { "bone": "head", "node": 2 },
                { "bone": "leftUpperArm", "node": 8 }, { "bone": "leftLowerArm", "node": 9 },
            ] },
            "blendShapeMaster": { "blendShapeGroups": [
                group("blink_l", shut[0]), group("blink_r", shut[1]), group("a", open),
            ] },
        } })
    } else {
        // Shapes are bound to nodes here.
        let preset = |node: usize| json!({ "morphTargetBinds": [{ "node": node, "index": 0, "weight": 1.0 }] });
        json!({ "VRMC_vrm": {
            "specVersion": "1.0",
            "meta": {
                "name": "Boxy", "authors": ["Someone", "Else"], "avatarPermission": "everyone",
                "commercialUsage": "corporation", "licenseUrl": "https://vrm.dev/licenses/1.0/",
            },
            "humanoid": { "humanBones": {
                "neck": { "node": 1 }, "head": { "node": 2 },
                "leftUpperArm": { "node": 8 }, "leftLowerArm": { "node": 9 },
            } },
            "expressions": { "preset": {
                "blinkLeft": preset(4), "blinkRight": preset(5), "aa": preset(6),
            } },
        } })
    };
    let file = json!({
        "asset": { "version": "2.0" }, "nodes": nodes, "meshes": meshes,
        "accessors": d.accessors, "bufferViews": d.views,
        "buffers": [{ "byteLength": d.bin.len() }], "extensions": vrm,
    });
    (file, d.bin)
}

fn read(bytes: &[u8]) -> (CharacterData, Details) {
    import(bytes, &Placement::default()).unwrap()
}

fn why(bytes: &[u8]) -> String {
    import(bytes, &Placement::default())
        .unwrap_err()
        .to_string()
}

fn points(data: &CharacterData, wanted: impl Fn(f32) -> bool) -> Vec<Vec3> {
    let vertices = data.parts.iter().flat_map(|p| &p.mesh.vertices);
    let some = vertices.filter(|v| wanted(v.lag));
    some.map(|v| Vec3::from(v.position)).collect()
}

#[test]
fn both_kinds_of_vrm_look_at_the_viewer_and_move() {
    for old in [true, false] {
        let (file, bin) = person(old);
        let (data, details) = read(&glb(&file, &bin));
        assert!(
            details.blinks && details.talks && details.placed,
            "{details:?}"
        );
        // The head is around the origin, the body below it.
        let head = points(&data, |lag| lag < 0.5);
        let (low, high) = head
            .iter()
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        assert!(
            low.x < -0.8 && high.x > 0.8 && low.y < -0.3 && high.y > 0.3,
            "{low} {high}"
        );
        let body = points(&data, |lag| lag == 1.0);
        assert!(body.iter().all(|p| p.y < low.y), "body under the head");
        // Lids and mouth are in front, the left lid on the wearer's left (the viewer's right).
        let middle = |m: Move| {
            let (_, shifts) = data.moves.iter().find(|(n, _)| *n == m).unwrap();
            let all = shifts
                .iter()
                .map(|(p, v, _)| Vec3::from(data.parts[*p].mesh.vertices[*v as usize].position));
            let by = shifts[0].2;
            assert!(by.y < 0.0 && by.x.abs() < 1e-4, "{m:?} moves down: {by}");
            all.sum::<Vec3>() / shifts.len() as f32
        };
        let (l, r, mouth) = (
            middle(Move::BlinkLeft),
            middle(Move::BlinkRight),
            middle(Move::Open),
        );
        assert!(l.x > 0.1 && r.x < -0.1, "{l} {r}");
        assert!(l.z > 0.5 && mouth.z > 0.5 && mouth.y < l.y, "{l} {mouth}");
        // The arm hangs down: it reaches low, not far out.
        let widest = body.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!(widest < 3.0, "arm held out to {widest}");
    }
}

#[test]
fn the_file_tells_its_author_and_license() {
    let (file, bin) = person(true);
    let (_, d) = read(&glb(&file, &bin));
    assert_eq!((d.name.as_str(), d.author.as_str()), ("Boxy", "Someone"));
    assert_eq!(
        d.license,
        [
            "Only the author may use it.",
            "Commercial use is not allowed.",
            "License: CC BY"
        ]
    );
    let (file, bin) = person(false);
    let (_, d) = read(&glb(&file, &bin));
    assert_eq!(d.author, "Someone, Else");
    assert_eq!(d.license[0], "Everyone may use it.");
}

/// A box without anything a face needs.
fn plain_box() -> (Value, Vec<u8>) {
    let mut d = Data::default();
    let (points, indices) = cube(Vec3::new(3.0, 5.0, 0.0), Vec3::new(1.0, 2.0, 1.0));
    let (p, i) = (d.points(&points), d.indices(&indices));
    let file = json!({
        "asset": { "version": "2.0" }, "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": p }, "indices": i }] }],
        "accessors": d.accessors, "bufferViews": d.views,
        "buffers": [{ "byteLength": d.bin.len() }],
    });
    (file, d.bin)
}

#[test]
fn other_models_are_centered_and_can_be_placed() {
    let (file, bin) = plain_box();
    let bytes = glb(&file, &bin);
    let (data, details) = read(&bytes);
    assert!(!details.blinks && !details.talks && !details.placed);
    let all = points(&data, |_| true);
    let middle = all.iter().sum::<Vec3>() / all.len() as f32;
    let top = all.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    assert!(
        middle.length() < 1e-4 && (top - 1.0).abs() < 1e-4,
        "{middle} {top}"
    );
    let place = Placement {
        turn: 90.0,
        size: 2.0,
        up: 0.5,
    };
    let (data, _) = import(&bytes, &place).unwrap();
    let top = points(&data, |_| true)
        .iter()
        .map(|p| p.y)
        .fold(f32::MIN, f32::max);
    assert!((top - 2.5).abs() < 1e-4, "{top}");
}

#[test]
fn unusable_files_say_why() {
    assert!(why(b"").contains("VRM or GLB"));
    assert!(why(b"PK\x03\x04 a zip file, renamed").contains("VRM or GLB"));
    let (file, bin) = plain_box();
    let mut old = glb(&file, &bin);
    old[4] = 1;
    assert!(why(&old).contains("old GLB"));
    let mut packed = file.clone();
    packed["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
    assert!(why(&glb(&packed, &bin)).contains("compress"));
    let mut huge = file.clone();
    huge["accessors"][0]["count"] = json!(4_000_000_000u64);
    assert!(why(&glb(&huge, &bin)).contains("too many"));
    let mut elsewhere = file.clone();
    elsewhere["bufferViews"][0]["buffer"] = json!(1);
    assert!(why(&glb(&elsewhere, &bin)).contains("other files"));
    let mut empty = file;
    empty["meshes"] = json!([]);
    assert!(matches!(
        import(&glb(&empty, &bin), &Placement::default()),
        Err(CharacterError::Empty)
    ));
}

/// Files with damage in all kinds of places give an answer, whatever it is, and never crash.
#[test]
fn damaged_files_never_crash() {
    let mut seed = 0x2545_F491u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below.max(1)
    };
    let (file, bin) = person(true);
    let good = glb(&file, &bin);
    for cut in (0..good.len()).step_by(97) {
        let _ = import(&good[..cut], &Placement::default());
    }
    // Numbers in the description replaced: indices, counts, offsets, types.
    let text = serde_json::to_string(&file).unwrap();
    let spots: Vec<usize> = text
        .char_indices()
        .filter(|(i, c)| c.is_ascii_digit() && !text.as_bytes()[i - 1].is_ascii_digit())
        .map(|(i, _)| i)
        .collect();
    let bad = [
        "0",
        "1",
        "7",
        "65535",
        "4294967295",
        "18446744073709551615",
        "-1",
        "1e38",
    ];
    for _ in 0..1500 {
        let at = spots[random(spots.len())];
        let end = at + text[at..].find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        let changed = format!("{}{}{}", &text[..at], bad[random(bad.len())], &text[end..]);
        if let Ok(json) = serde_json::from_str::<Value>(&changed) {
            let _ = import(&glb(&json, &bin), &Placement::default());
        }
    }
    for _ in 0..1500 {
        let mut bytes = good.clone();
        for _ in 0..4 {
            let i = random(bytes.len());
            bytes[i] = random(256) as u8;
        }
        let _ = import(&bytes, &Placement::default());
    }
}

const SIZE: u32 = 240;

/// Draws a character over a green camera picture, as a mask.
fn mask(data: CharacterData, faces: &[FacePose]) -> Vec<Vec<u8>> {
    let gpu = GpuContext::new_headless(&GpuOptions::default())
        .or_else(|_| {
            GpuContext::new_headless(&GpuOptions {
                force_software: true,
                ..Default::default()
            })
        })
        .expect("a GPU adapter (hardware or software)");
    let compositor = Compositor::new(&gpu);
    let renderer = ModelRenderer::new(&gpu, &compositor.source_bindings());
    let green =
        estream_gpu::upload_texture(&gpu, "camera", 1, 1, MODEL_OUTPUT_FORMAT, &[0, 255, 0, 255]);
    let green = compositor.create_source_binding(&gpu, &green.create_view(&Default::default()));
    let character = Arc::new(Character::new(&gpu, &renderer, data));
    let mut avatar = Avatar::new(&gpu, renderer, character);
    let out = gpu.create_render_texture("mask", SIZE, SIZE, MODEL_OUTPUT_FORMAT);
    let look = Look {
        size: 0.1,
        color: None,
    };
    let draw = |face: &FacePose| {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let view = out.create_view(&Default::default());
        let size = Vec2::splat(SIZE as f32);
        avatar.draw(&gpu, &mut encoder, face, &look, Some(&green), &view, size);
        gpu.queue.submit([encoder.finish()]);
        readback::read_texture(&gpu, &out).unwrap()
    };
    faces.iter().map(draw).collect()
}

/// Whatever is imported, a mask leaves nothing of the face's circle uncovered, and never shows
/// a body that isn't the user's.
#[test]
fn an_imported_mask_covers_the_face_even_with_holes() {
    let mut faces = Vec::new();
    for yaw in [-1.0, 0.0, 0.8] {
        for pitch in [-0.5, 0.0, 0.5] {
            faces.push(FacePose {
                head: HeadPose {
                    center: Vec2::splat(SIZE as f32 / 2.0),
                    eye_span: 40.0,
                    radius: 60.0,
                    rotation: Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.2),
                },
                eye_left: 0.0,
                eye_right: 1.0,
                mouth: 1.0,
                expression: Expression::default(),
            });
        }
    }
    let (person_file, person_bin) = person(false);
    let (mut thin, thin_bin) = plain_box();
    // Almost nothing to see: a thin stick.
    thin["nodes"][0]["scale"] = json!([0.01, 1.0, 0.01]);
    for (name, bytes) in [
        ("person", glb(&person_file, &person_bin)),
        ("stick", glb(&thin, &thin_bin)),
    ] {
        let (data, _) = read(&bytes);
        for (face, pixels) in faces.iter().zip(mask(data, &faces)) {
            let at = |x: u32, y: u32| {
                let i = ((y * SIZE + x) * 4) as usize;
                [pixels[i], pixels[i + 1], pixels[i + 2]]
            };
            let middle = SIZE as f32 / 2.0;
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let from = Vec2::new(x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
                    let [r, g, b] = at(x, y);
                    if from.length() < 60.0 {
                        assert!(
                            g < 250 || r > 20 || b > 20,
                            "{name}: camera visible at {x},{y} for {:?}",
                            face.head.rotation
                        );
                    }
                }
            }
            assert_eq!(at(120, 238), [0, 255, 0], "{name}: no body in a mask");
        }
    }
}
