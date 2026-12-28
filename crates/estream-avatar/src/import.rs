//! Characters from the user's own files: VRM avatars (0.x and 1.0) and other GLB models.
//!
//! The model is posed once while loading: arms down, everything in the units of [`CharacterData`].
//! Afterwards it only needs two transforms, the head's and the body's, and each vertex knows how
//! much it follows which ([`ModelVertex::lag`]). Everything the face does (blinking, talking, looking
//! around) becomes a list of vertices and how far they move.

use crate::character::{Body, CharacterData, CharacterError, Move, Part, Role};
use crate::glb::{Glb, float, floats, index, line, list, text, unusable};
use estream_gpu::{Alpha, Material, MeshData, ModelPicture, ModelVertex, Toon};
use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Cursor;

const MAX_VERTICES: usize = 1_000_000;
const MAX_TRIANGLES: usize = 1_000_000;
const MAX_PARTS: usize = 512;
const MAX_PICTURES: usize = 64;
const MAX_SHAPES: usize = 1024;
/// Half the width of an imported face, in units.
const HALF_FACE: f32 = 0.85;
/// Where the picture of the body fades out, and over what distance.
const FADE: (f32, f32) = (-4.2, 0.9);
/// How far eyes turn when looking fully aside and up (radians), and jaws when fully open.
const GAZE: (f32, f32) = (0.2, 0.14);
const JAW: f32 = 0.3;

/// How a model without a known head is put in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Turned to face the viewer, in degrees.
    pub turn: f32,
    /// 1 fits the head.
    pub size: f32,
    /// Moved up (or down) in units: half a head.
    pub up: f32,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            turn: 0.0,
            size: 1.0,
            up: 0.0,
        }
    }
}

/// What the file says about itself, and what the model can do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub name: String,
    pub author: String,
    /// What the author allows, one sentence each. Empty: the file doesn't say.
    pub license: Vec<String>,
    pub blinks: bool,
    pub talks: bool,
    /// The head was found by name, so it needs no [`Placement`].
    pub placed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Only {
    Everything,
    /// Points that also move when talking.
    Mouth,
    /// Points above the eyes that don't move when blinking or talking.
    Brows,
}

/// A face shape in the file that counts towards a move.
#[derive(Clone, Copy)]
struct Bind {
    mesh: usize,
    target: usize,
    weight: f32,
    only: Only,
}

/// The moves a name in a file can stand for. Within a move, the first group with a match counts.
const NAMES: &[(&[Move], &[&[&str]])] = {
    use Move::*;
    &[
        (
            &[BlinkLeft],
            &[
                &["eyeblinkleft", "eyeblinkl"],
                &["fcleyeclosel", "blinkleft", "blinkl"],
            ],
        ),
        (
            &[BlinkRight],
            &[
                &["eyeblinkright", "eyeblinkr"],
                &["fcleyecloser", "blinkright", "blinkr"],
            ],
        ),
        (
            &[BlinkLeft, BlinkRight],
            &[
                &["fcleyeclose"],
                &["eyesclosed", "eyeclose", "blink", "まばたき"],
            ],
        ),
        (
            &[Open],
            &[
                &["jawopen"],
                &["fclmtha"],
                &["visemeaa", "vaa"],
                &["mouthopen", "あ"],
            ],
        ),
        (
            &[Smile],
            &[
                &[
                    "mouthsmileleft",
                    "mouthsmileright",
                    "mouthsmilel",
                    "mouthsmiler",
                ],
                &["fclmthfun"],
                &["mouthsmile", "smile"],
            ],
        ),
        (
            &[Frown],
            &[
                &[
                    "mouthfrownleft",
                    "mouthfrownright",
                    "mouthfrownl",
                    "mouthfrownr",
                ],
                &["fclmthsorrow"],
                &["mouthfrown", "mouthsad"],
            ],
        ),
        (
            &[Pucker],
            &[&["mouthpucker"], &["fclmthu"], &["visemeu", "vou"]],
        ),
        (
            &[BrowUpLeft, BrowUpRight],
            &[
                &["browinnerup", "browouterupleft", "browouterupright"],
                &["fclbrwsurprised"],
                &["browsup", "browup"],
            ],
        ),
        (
            &[BrowDownLeft, BrowDownRight],
            &[
                &["browdownleft", "browdownright", "browdownl", "browdownr"],
                &["fclbrwangry"],
                &["browsdown", "browdown"],
            ],
        ),
        (&[LookLeft], &[&["eyelookoutleft", "eyelookinright"]]),
        (&[LookRight], &[&["eyelookoutright", "eyelookinleft"]]),
        (&[LookUp], &[&["eyelookupleft", "eyelookupright"]]),
        (&[LookDown], &[&["eyelookdownleft", "eyelookdownright"]]),
    ]
};

/// VRM's own names (0.x, 1.0) for a move.
const PRESETS: &[(&str, &str, &[Move], Only)] = {
    use Move::*;
    &[
        ("blink_l", "blinkLeft", &[BlinkLeft], Only::Everything),
        ("blink_r", "blinkRight", &[BlinkRight], Only::Everything),
        ("blink", "blink", &[BlinkLeft, BlinkRight], Only::Everything),
        ("a", "aa", &[Open], Only::Everything),
        ("u", "ou", &[Pucker], Only::Everything),
        ("lookleft", "lookLeft", &[LookLeft], Only::Everything),
        ("lookright", "lookRight", &[LookRight], Only::Everything),
        ("lookup", "lookUp", &[LookUp], Only::Everything),
        ("lookdown", "lookDown", &[LookDown], Only::Everything),
        // Whole moods, which also close the eyes: only a part of them is wanted.
        ("joy", "happy", &[Smile], Only::Mouth),
        ("sorrow", "sad", &[Frown], Only::Mouth),
        (
            "surprised",
            "surprised",
            &[BrowUpLeft, BrowUpRight],
            Only::Brows,
        ),
        (
            "angry",
            "angry",
            &[BrowDownLeft, BrowDownRight],
            Only::Brows,
        ),
    ]
};

/// Letters and digits in lower case, for comparing names from different programs.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Bones of a person that matter here, as node numbers.
#[derive(Default)]
struct Bones {
    head: Option<usize>,
    neck: Option<usize>,
    jaw: Option<usize>,
    eyes: [Option<usize>; 2],
    /// Upper arm and lower arm, left and right.
    arms: [[Option<usize>; 2]; 2],
}

impl Bones {
    fn from_vrm(vrm: Option<&Value>, vrm1: Option<&Value>) -> Option<Self> {
        let mut map = HashMap::new();
        if let Some(vrm) = vrm {
            for bone in list(vrm.get("humanoid")?, "humanBones") {
                map.insert(text(bone, "bone").to_owned(), index(bone, "node"));
            }
        } else {
            let bones = vrm1?.get("humanoid")?.get("humanBones")?.as_object()?;
            for (name, bone) in bones {
                map.insert(name.clone(), index(bone, "node"));
            }
        }
        let find = |name: &str| map.get(name).copied().flatten();
        Some(Self {
            head: find("head"),
            neck: find("neck"),
            jaw: find("jaw"),
            eyes: ["leftEye", "rightEye"].map(find),
            arms: [
                ["leftUpperArm", "leftLowerArm"],
                ["rightUpperArm", "rightLowerArm"],
            ]
            .map(|a| a.map(find)),
        })
    }

    /// By the names common programs use (Mixamo, Ready Player Me, Blender, Unreal).
    fn from_names(nodes: &[Value]) -> Self {
        let names: Vec<String> = nodes
            .iter()
            .map(|n| {
                let name = text(n, "name");
                plain(name.rsplit(':').next().unwrap_or(name))
            })
            .collect();
        let find = |wanted: &[&str]| {
            let mut of = wanted.iter();
            of.find_map(|w| {
                names
                    .iter()
                    .position(|n| n.trim_start_matches("bip001") == *w)
            })
        };
        Self {
            head: find(&["head", "jbipchead", "headbone"]),
            neck: find(&["neck", "jbipcneck", "neck01"]),
            jaw: find(&["jaw", "jawbone"]),
            eyes: [
                find(&["lefteye", "eyel", "eyeleft"]),
                find(&["righteye", "eyer", "eyeright"]),
            ],
            arms: [
                [
                    find(&["leftarm", "leftupperarm", "upperarml", "larm"]),
                    find(&["leftforearm", "leftlowerarm", "lowerarml", "forearml"]),
                ],
                [
                    find(&["rightarm", "rightupperarm", "upperarmr", "rarm"]),
                    find(&["rightforearm", "rightlowerarm", "lowerarmr", "forearmr"]),
                ],
            ],
        }
    }
}

/// Every node's place with the arms hanging down.
fn relaxed(
    nodes: &[Value],
    places: &[Mat4],
    parents: &[Option<usize>],
    bones: &Bones,
) -> Vec<Mat4> {
    let mut out = places.to_vec();
    // Helper bones that follow another one without being attached to it.
    let leader: Vec<Option<usize>> = nodes
        .iter()
        .map(|node| {
            let kinds = Glb::extension(node, "VRMC_node_constraint")?.get("constraint")?;
            index(kinds.as_object()?.values().next()?, "source")
        })
        .collect();
    for [upper, lower] in bones.arms {
        let (Some(upper), Some(lower)) = (upper, lower) else {
            continue;
        };
        let (Some(shoulder), Some(elbow)) = (places.get(upper), places.get(lower)) else {
            continue;
        };
        let (shoulder, elbow) = (shoulder.w_axis.truncate(), elbow.w_axis.truncate());
        let along = (elbow - shoulder).normalize_or_zero();
        if along == Vec3::ZERO {
            continue;
        }
        let down = Vec3::new(0.24 * along.x.signum(), -1.0, 0.0).normalize();
        let turn = Mat4::from_translation(shoulder)
            * Mat4::from_quat(Quat::from_rotation_arc(along, down))
            * Mat4::from_translation(-shoulder);
        for (i, place) in out.iter_mut().enumerate() {
            let follows = |n: usize| {
                let leader = leader.get(n).copied().flatten();
                n == upper || leader.is_some_and(|l| line(parents, l).any(|n| n == upper))
            };
            if line(parents, i).any(follows) {
                *place = turn * *place;
            }
        }
    }
    out
}

/// Linear value of an sRGB one.
pub(crate) fn srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A material, which picture it needs, how that is moved on the surface, and when it is drawn.
struct Look {
    material: Material,
    texture: Option<usize>,
    /// Offset and scale of the picture.
    fit: [f32; 4],
    order: (u8, i64),
}

fn read_look(glb: &Glb<'_>, i: Option<usize>, vrm: Option<&Value>) -> Look {
    let none = Value::Null;
    let source = i
        .and_then(|i| list(&glb.json, "materials").get(i))
        .unwrap_or(&none);
    let pbr = source.get("pbrMetallicRoughness").unwrap_or(&none);
    let base = pbr.get("baseColorTexture");
    let mut texture = base.and_then(|t| index(t, "index"));
    let mut fit = [0.0, 0.0, 1.0, 1.0];
    if let Some(t) = base.and_then(|t| Glb::extension(t, "KHR_texture_transform")) {
        let [x, y] = floats(t, "offset", [0.0; 2]);
        let [w, h] = floats(t, "scale", [1.0; 2]);
        fit = [x, y, w, h];
    }
    let [r, g, b, a] = floats(pbr, "baseColorFactor", [1.0; 4]);
    // Light from a picture would need that picture; without it, all of the part would shine.
    let glow = if source.get("emissiveTexture").is_some() {
        [0.0; 3]
    } else {
        floats(source, "emissiveFactor", [0.0; 3])
    };
    let mut alpha = match text(source, "alphaMode") {
        "MASK" => Alpha::Cut(float(source, "alphaCutoff", 0.5)),
        "BLEND" => Alpha::Blend(false),
        _ => Alpha::Opaque,
    };
    let mut material = Material {
        color: [r, g, b],
        metal: float(pbr, "metallicFactor", 1.0).clamp(0.0, 1.0),
        rough: float(pbr, "roughnessFactor", 1.0).clamp(0.0, 1.0),
        glow,
        opacity: a.clamp(0.0, 1.0),
        ..Default::default()
    };
    if pbr.get("metallicRoughnessTexture").is_some() {
        // The picture says where it is metal; mostly it isn't.
        material.metal = 0.0;
        material.rough = 0.6;
    }
    let mut queue = 0;

    let old = i
        .zip(vrm)
        .and_then(|(i, vrm)| list(vrm, "materialProperties").get(i))
        .filter(|m| text(m, "shader").contains("MToon") || text(m, "shader").contains("Unlit"));
    if let Some(m) = old {
        let numbers = m.get("floatProperties").unwrap_or(&none);
        let vectors = m.get("vectorProperties").unwrap_or(&none);
        let color = floats(vectors, "_Color", [1.0; 4]);
        material.color = [color[0], color[1], color[2]].map(srgb);
        material.opacity = color[3].clamp(0.0, 1.0);
        let shade = floats(vectors, "_ShadeColor", [0.97, 0.81, 0.86, 1.0]);
        let shift = float(numbers, "_ShadeShift", 0.0).clamp(-1.0, 1.0);
        let hard = float(numbers, "_ShadeToony", 0.9).clamp(0.0, 1.0);
        // The shadow ends at `shift`, full light starts at `most`.
        let most = 1.0 + (shift - 1.0) * hard;
        let lit = text(m, "shader").contains("Unlit");
        material.toon = Some(Toon {
            shade: if lit {
                material.color
            } else {
                [shade[0], shade[1], shade[2]].map(srgb)
            },
            shift: -(most + shift) * 0.5,
            hard: 1.0 - (most - shift) * 0.5,
        });
        if let Some(t) = m
            .get("textureProperties")
            .and_then(|t| index(t, "_MainTex"))
        {
            texture = Some(t);
        }
        alpha = match float(numbers, "_BlendMode", 0.0) as i32 {
            1 => Alpha::Cut(float(numbers, "_Cutoff", 0.5)),
            2 => Alpha::Blend(false),
            3 => Alpha::Blend(true),
            _ => Alpha::Opaque,
        };
        queue = m.get("renderQueue").and_then(Value::as_i64).unwrap_or(0);
    } else if let Some(m) = Glb::extension(source, "VRMC_materials_mtoon") {
        material.toon = Some(Toon {
            shade: floats(m, "shadeColorFactor", [1.0; 3]),
            shift: float(m, "shadingShiftFactor", 0.0).clamp(-1.0, 1.0),
            hard: float(m, "shadingToonyFactor", 0.9).clamp(0.0, 1.0),
        });
        if alpha == Alpha::Blend(false)
            && m.get("transparentWithZWrite") == Some(&Value::Bool(true))
        {
            alpha = Alpha::Blend(true);
        }
        queue = m
            .get("renderQueueOffsetNumber")
            .and_then(Value::as_i64)
            .unwrap_or(0);
    } else if Glb::extension(source, "KHR_materials_unlit").is_some() {
        material.toon = Some(Toon {
            shade: material.color,
            shift: 0.0,
            hard: 0.5,
        });
    }
    if let Some(toon) = &mut material.toon {
        // Black shadows count on extra light that other programs add.
        for (s, c) in toon.shade.iter_mut().zip(material.color) {
            *s = s.max(c * 0.4);
        }
    }
    material.alpha = alpha;
    let group = match alpha {
        Alpha::Opaque => 0,
        Alpha::Cut(_) => 1,
        Alpha::Blend(true) => 2,
        Alpha::Blend(false) => 3,
    };
    Look {
        material,
        texture,
        fit,
        order: (group, queue),
    }
}

/// The picture of texture `i`, at most `most` pixels large.
fn read_picture(glb: &Glb<'_>, i: usize, most: u32) -> Option<ModelPicture> {
    let texture = list(&glb.json, "textures").get(i)?;
    let webp = Glb::extension(texture, "EXT_texture_webp").and_then(|t| index(t, "source"));
    let source = webp.or_else(|| index(texture, "source"))?;
    let view = index(list(&glb.json, "images").get(source)?, "bufferView")?;
    let (bytes, _) = glb.view(view).ok()?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width().max(picture.height()) > most {
        picture = picture.resize(most, most, image::imageops::FilterType::Triangle);
    }
    let picture = picture.to_rgba8();
    Some(ModelPicture {
        width: picture.width(),
        height: picture.height(),
        rgba: picture.into_raw(),
    })
}

/// Which face shapes make which move.
fn read_binds(
    glb: &Glb<'_>,
    vrm: Option<&Value>,
    vrm1: Option<&Value>,
) -> HashMap<Move, Vec<Bind>> {
    let mut binds: HashMap<Move, Vec<Bind>> = HashMap::new();
    let meshes = list(&glb.json, "meshes");
    let none = Value::Null;

    // Names come first for moods: they say exactly what moves. VRM's presets come first otherwise.
    let names: Vec<Vec<String>> = meshes
        .iter()
        .map(|mesh| {
            let own = mesh.get("extras").unwrap_or(&none);
            let first = list(mesh, "primitives").first().unwrap_or(&none);
            let first = first.get("extras").unwrap_or(&none);
            let from = if list(own, "targetNames").is_empty() {
                first
            } else {
                own
            };
            let all = list(from, "targetNames").iter().take(MAX_SHAPES);
            all.map(|n| plain(n.as_str().unwrap_or_default())).collect()
        })
        .collect();
    let by_name = |moves: &[Move], binds: &mut HashMap<Move, Vec<Bind>>| {
        for (to, groups) in NAMES
            .iter()
            .filter(|(to, _)| to.iter().all(|m| moves.contains(m)))
        {
            if to.iter().any(|m| binds.contains_key(m)) {
                continue;
            }
            for group in *groups {
                let mut found = Vec::new();
                for (mesh, names) in names.iter().enumerate() {
                    for (target, name) in names.iter().enumerate() {
                        if group.iter().any(|g| name.ends_with(g)) {
                            found.push(Bind {
                                mesh,
                                target,
                                weight: 1.0,
                                only: Only::Everything,
                            });
                        }
                    }
                }
                if !found.is_empty() {
                    for m in *to {
                        binds.insert(*m, found.clone());
                    }
                    break;
                }
            }
        }
    };
    let moods = {
        use Move::*;
        [
            Smile,
            Frown,
            BrowUpLeft,
            BrowUpRight,
            BrowDownLeft,
            BrowDownRight,
        ]
    };
    by_name(&moods, &mut binds);

    let nodes = list(&glb.json, "nodes");
    for (old, new, moves, only) in PRESETS {
        if moves.iter().any(|m| binds.contains_key(m)) {
            continue;
        }
        let mut found = Vec::new();
        if let Some(vrm) = vrm {
            let groups = list(
                vrm.get("blendShapeMaster").unwrap_or(&none),
                "blendShapeGroups",
            );
            let group = groups
                .iter()
                .find(|g| text(g, "presetName").eq_ignore_ascii_case(old));
            for bind in group.map_or(&[][..], |g| list(g, "binds")) {
                if let (Some(mesh), Some(target)) = (index(bind, "mesh"), index(bind, "index")) {
                    found.push(Bind {
                        mesh,
                        target,
                        weight: float(bind, "weight", 100.0) / 100.0,
                        only: *only,
                    });
                }
            }
        } else if let Some(vrm1) = vrm1 {
            let presets = vrm1.get("expressions").and_then(|e| e.get("preset"));
            let preset = presets.and_then(|p| p.get(new)).unwrap_or(&none);
            for bind in list(preset, "morphTargetBinds") {
                let node = index(bind, "node").and_then(|n| nodes.get(n));
                if let (Some(mesh), Some(target)) =
                    (node.and_then(|n| index(n, "mesh")), index(bind, "index"))
                {
                    found.push(Bind {
                        mesh,
                        target,
                        weight: float(bind, "weight", 1.0),
                        only: *only,
                    });
                }
            }
        }
        if !found.is_empty() {
            for m in *moves {
                binds.insert(*m, found.clone());
            }
        }
    }
    by_name(&Move::ALL, &mut binds);
    binds
}

fn details(glb: &Glb<'_>, vrm: Option<&Value>, vrm1: Option<&Value>) -> Details {
    let none = Value::Null;
    // Shown in the app: one line, not endless.
    let clean = |s: &str| {
        let s: String = s.chars().filter(|c| !c.is_control()).take(200).collect();
        s.trim().to_owned()
    };
    let mut d = Details::default();
    if let Some(meta) = vrm.and_then(|v| v.get("meta")) {
        d.name = clean(text(meta, "title"));
        d.author = clean(text(meta, "author"));
        d.license.extend(
            match text(meta, "allowedUserName") {
                "OnlyAuthor" => Some("Only the author may use it."),
                "ExplicitlyLicensedPerson" => {
                    Some("Only people the author has allowed may use it.")
                }
                "Everyone" => Some("Everyone may use it."),
                _ => None,
            }
            .map(str::to_owned),
        );
        // The misspelling is in the format.
        d.license.extend(
            match text(meta, "commercialUssageName") {
                "Allow" => Some("Commercial use is allowed."),
                "Disallow" => Some("Commercial use is not allowed."),
                _ => None,
            }
            .map(str::to_owned),
        );
        let license = clean(&text(meta, "licenseName").replace('_', " "));
        let url = clean(text(meta, "otherLicenseUrl"));
        if !license.is_empty() && license != "Other" {
            d.license.push(format!("License: {license}"));
        } else if !url.is_empty() {
            d.license.push(format!("License: {url}"));
        }
    } else if let Some(meta) = vrm1.and_then(|v| v.get("meta")) {
        d.name = clean(text(meta, "name"));
        let authors: Vec<&str> = list(meta, "authors")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        d.author = clean(&authors.join(", "));
        d.license.push(
            match text(meta, "avatarPermission") {
                "everyone" => "Everyone may use it.",
                "onlySeparatelyLicensedPerson" => "Only people the author has allowed may use it.",
                _ => "Only the author may use it.",
            }
            .to_owned(),
        );
        d.license.push(
            match text(meta, "commercialUsage") {
                "corporation" => "Commercial use is allowed.",
                "personalProfit" => "One person may earn money with it, companies may not.",
                _ => "Commercial use is not allowed.",
            }
            .to_owned(),
        );
        if text(meta, "creditNotation") != "unnecessary" {
            d.license.push("The author wants to be credited.".into());
        }
        let url = clean(text(meta, "licenseUrl"));
        if !url.is_empty() {
            d.license.push(format!("License: {url}"));
        }
    } else {
        let asset = glb.json.get("asset").unwrap_or(&none);
        let extras = asset.get("extras").unwrap_or(&none);
        d.name = clean(text(extras, "title"));
        d.author = clean(text(extras, "author"));
        let license = clean(text(extras, "license"));
        let copyright = clean(text(asset, "copyright"));
        if !license.is_empty() {
            d.license.push(format!("License: {license}"));
        }
        if !copyright.is_empty() {
            d.license.push(format!("Copyright: {copyright}"));
        }
    }
    d
}

/// A part before it is moved to its final place.
struct Piece {
    vertices: Vec<ModelVertex>,
    indices: Vec<u32>,
    look: Look,
}

/// Movements while loading: the piece and vertex, and how far it goes.
type Moves = HashMap<Move, HashMap<(usize, u32), Vec3>>;

struct Loader<'a> {
    glb: &'a Glb<'a>,
    parents: Vec<Option<usize>>,
    places: Vec<Mat4>,
    bones: Bones,
    binds: HashMap<Move, Vec<Bind>>,
    old: Option<&'a Value>,
    pieces: Vec<Piece>,
    moves: Moves,
    /// Vertices weighted to the left eye, right eye and jaw bone.
    held: [Vec<((usize, u32), f32)>; 3],
    total: (usize, usize),
}

impl Loader<'_> {
    /// How much node `n` leaves things to the body, 0 being the head.
    fn lag(&self, n: usize) -> f32 {
        let Some(head) = self.bones.head else {
            return 0.0;
        };
        if line(&self.parents, n).any(|p| p == head) {
            0.0
        } else if Some(n) == self.bones.neck {
            0.5
        } else {
            1.0
        }
    }

    fn holder(&self, n: usize) -> Option<usize> {
        let [left, right] = self.bones.eyes;
        [left, right, self.bones.jaw]
            .iter()
            .position(|b| b.is_some_and(|b| line(&self.parents, n).any(|p| p == b)))
    }

    fn mesh(&mut self, node: usize) -> Result<(), CharacterError> {
        let glb = self.glb;
        let source = &list(&glb.json, "nodes")[node];
        let Some(mesh_index) = index(source, "mesh") else {
            return Ok(());
        };
        let Some(mesh) = list(&glb.json, "meshes").get(mesh_index) else {
            return Ok(());
        };
        // Each joint's transform, how much it lags, and whether it is an eye or the jaw.
        let mut joints: Vec<(Mat4, f32, Option<usize>)> = Vec::new();
        if let Some(skin) = index(source, "skin").and_then(|s| list(&glb.json, "skins").get(s)) {
            let inverse = match index(skin, "inverseBindMatrices") {
                Some(i) => glb.numbers::<16>(i)?,
                None => Vec::new(),
            };
            for (k, joint) in list(skin, "joints").iter().enumerate() {
                let n = joint.as_u64().unwrap_or(u64::MAX) as usize;
                let place = self.places.get(n).copied().unwrap_or(Mat4::IDENTITY);
                let inverse = inverse.get(k).map_or(Mat4::IDENTITY, Mat4::from_cols_array);
                joints.push((place * inverse, self.lag(n), self.holder(n)));
            }
        }
        let own = (self.places[node], self.lag(node), self.holder(node));

        for primitive in list(mesh, "primitives") {
            // Triangles only.
            if index(primitive, "mode").unwrap_or(4) != 4 {
                continue;
            }
            let none = Value::Null;
            let attributes = primitive.get("attributes").unwrap_or(&none);
            let Some(positions) = index(attributes, "POSITION") else {
                continue;
            };
            let positions = glb.numbers::<3>(positions)?;
            let indices: Vec<u32> = match index(primitive, "indices") {
                Some(i) => glb.wholes::<1>(i)?.into_iter().map(|[i]| i).collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let look = read_look(glb, index(primitive, "material"), self.old);

            // Files often share one list of vertices between parts: keep the ones used here.
            let mut new = vec![u32::MAX; positions.len()];
            let mut used = Vec::new();
            let mut kept = Vec::with_capacity(indices.len());
            for t in indices.as_chunks::<3>().0 {
                if t.iter().any(|i| *i as usize >= positions.len()) {
                    continue;
                }
                for i in t {
                    let slot = &mut new[*i as usize];
                    if *slot == u32::MAX {
                        *slot = used.len() as u32;
                        used.push(*i as usize);
                    }
                    kept.push(*slot);
                }
            }
            if kept.is_empty() {
                continue;
            }
            self.total.0 += used.len();
            self.total.1 += kept.len() / 3;
            if self.total.0 > MAX_VERTICES || self.total.1 > MAX_TRIANGLES {
                return Err(unusable("it has too many triangles"));
            }
            if self.pieces.len() >= MAX_PARTS {
                return Err(unusable("it has too many parts"));
            }

            let normals = match index(attributes, "NORMAL") {
                Some(i) => glb.numbers::<3>(i)?,
                None => flat_normals(&positions, &indices),
            };
            let uvs = match index(attributes, "TEXCOORD_0") {
                Some(i) => glb.numbers::<2>(i)?,
                None => Vec::new(),
            };
            let skinned = match (
                index(attributes, "JOINTS_0"),
                index(attributes, "WEIGHTS_0"),
            ) {
                (Some(j), Some(w)) if !joints.is_empty() => {
                    Some((glb.wholes::<4>(j)?, glb.numbers::<4>(w)?))
                }
                _ => None,
            };

            let piece = self.pieces.len();
            let mut frames = Vec::with_capacity(used.len());
            let mut vertices = Vec::with_capacity(used.len());
            for (slot, &i) in used.iter().enumerate() {
                let (mut place, mut lag) = (own.0, own.1);
                let at = (piece, slot as u32);
                let mut hold = [0.0f32; 3];
                let weights = skinned
                    .as_ref()
                    .and_then(|(j, w)| Some((j.get(i)?, w.get(i)?)))
                    .filter(|(_, w)| w.iter().sum::<f32>() > 1e-4);
                if let Some((which, weights)) = weights {
                    let sum: f32 = weights.iter().sum();
                    (place, lag) = (Mat4::ZERO, 0.0);
                    for (j, w) in which.iter().zip(weights) {
                        if let Some((m, l, holder)) = joints.get(*j as usize) {
                            place += *m * (w / sum);
                            lag += l * w / sum;
                            if let Some(h) = holder {
                                hold[*h] += w / sum;
                            }
                        }
                    }
                } else if let Some(h) = own.2 {
                    hold[h] = 1.0;
                }
                for (list, w) in self.held.iter_mut().zip(hold) {
                    if w > 0.01 {
                        list.push((at, w));
                    }
                }
                let frame = Mat3::from_mat4(place);
                let normal = normals.get(i).map_or(Vec3::Z, |n| frame * Vec3::from(*n));
                let [u, v] = uvs.get(i).copied().unwrap_or_default();
                vertices.push(ModelVertex {
                    position: place.transform_point3(Vec3::from(positions[i])).into(),
                    normal: normal.normalize_or(Vec3::Z).into(),
                    uv: [u * look.fit[2] + look.fit[0], v * look.fit[3] + look.fit[1]],
                    lag: lag.clamp(0.0, 1.0),
                });
                frames.push(frame);
            }

            let targets = list(primitive, "targets");
            let mut read: HashMap<usize, Vec<[f32; 3]>> = HashMap::new();
            for (m, binds) in &self.binds {
                for bind in binds.iter().filter(|b| b.mesh == mesh_index) {
                    let Some(shape) = targets.get(bind.target) else {
                        continue;
                    };
                    let Some(i) = index(shape, "POSITION") else {
                        continue;
                    };
                    if let std::collections::hash_map::Entry::Vacant(e) = read.entry(bind.target) {
                        e.insert(glb.numbers::<3>(i)?);
                    }
                    let deltas = &read[&bind.target];
                    let to = self.moves.entry(*m).or_default();
                    for (slot, &i) in used.iter().enumerate() {
                        let d = deltas.get(i).map_or(Vec3::ZERO, |d| Vec3::from(*d));
                        if d != Vec3::ZERO {
                            *to.entry((piece, slot as u32)).or_default() +=
                                frames[slot] * d * bind.weight;
                        }
                    }
                }
            }
            self.pieces.push(Piece {
                vertices,
                indices: kept,
                look,
            });
        }
        Ok(())
    }

    /// Looking around with eye bones, and talking with a jaw bone, where no shapes do it.
    fn bones_move(&mut self, facing: Mat4) {
        let turned = |at: Vec3, origin: Vec3, axis: Vec3| axis.cross(at - origin);
        // The model's own right, up and front.
        let (right, up) = (facing.x_axis.truncate(), facing.y_axis.truncate());
        let point = |pieces: &[Piece], (p, v): (usize, u32)| {
            Vec3::from(pieces[p].vertices[v as usize].position)
        };
        let origin = |bone: Option<usize>| {
            let place = bone.and_then(|b| self.places.get(b));
            place.map(|p| p.w_axis.truncate())
        };
        let looks = [
            Move::LookLeft,
            Move::LookRight,
            Move::LookUp,
            Move::LookDown,
        ];
        if !looks.iter().any(|m| self.moves.contains_key(m)) {
            for (held, bone) in self.held.iter().zip(self.bones.eyes) {
                let Some(origin) = origin(bone) else { continue };
                for (at, w) in held {
                    let p = point(&self.pieces, *at);
                    let aside = turned(p, origin, up * GAZE.0) * *w;
                    let down = turned(p, origin, right * GAZE.1) * *w;
                    for (m, d) in looks.iter().zip([aside, -aside, -down, down]) {
                        *self.moves.entry(*m).or_default().entry(*at).or_default() += d;
                    }
                }
            }
        }
        if !self.moves.contains_key(&Move::Open)
            && let Some(origin) = origin(self.bones.jaw)
        {
            let to: HashMap<_, _> = self.held[2]
                .iter()
                .map(|(at, w)| {
                    let p = point(&self.pieces, *at);
                    (*at, turned(p, origin, right * JAW) * *w)
                })
                .collect();
            if !to.is_empty() {
                self.moves.insert(Move::Open, to);
            }
        }
    }
}

/// Normals for models without any: each point faces like the triangles around it.
fn flat_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for t in indices.as_chunks::<3>().0 {
        let at = t.map(|i| positions.get(i as usize).map(|p| Vec3::from(*p)));
        if let [Some(a), Some(b), Some(c)] = at {
            let n = (b - a).cross(c - a);
            t.iter().for_each(|i| sums[*i as usize] += n);
        }
    }
    sums.iter()
        .map(|n| n.normalize_or(Vec3::Z).into())
        .collect()
}

/// Smallest and largest corner.
fn bounds(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |b, p| {
        let (low, high) = b.unwrap_or((p, p));
        Some((low.min(p), high.max(p)))
    })
}

/// Reads a VRM or GLB file. Takes a moment for large ones: not for the video or UI thread.
pub fn import(
    bytes: &[u8],
    placement: &Placement,
) -> Result<(CharacterData, Details), CharacterError> {
    let glb = Glb::parse(bytes)?;
    let vrm = Glb::extension(&glb.json, "VRM");
    let vrm1 = Glb::extension(&glb.json, "VRMC_vrm");
    let nodes = list(&glb.json, "nodes");
    if nodes.len() > 100_000 {
        return Err(unusable("it has too many parts"));
    }
    let bones = Bones::from_vrm(vrm, vrm1).unwrap_or_else(|| Bones::from_names(nodes));
    let mut details = details(&glb, vrm, vrm1);
    let parents = glb.parents();
    let rest = glb.places(&parents);
    let places = relaxed(nodes, &rest, &parents, &bones);
    let binds = read_binds(&glb, vrm, vrm1);
    let mut loader = Loader {
        glb: &glb,
        parents,
        places,
        bones,
        binds,
        old: vrm,
        pieces: Vec::new(),
        moves: HashMap::new(),
        held: Default::default(),
        total: (0, 0),
    };
    for node in 0..nodes.len() {
        loader.mesh(node)?;
    }
    if loader.pieces.is_empty() {
        return Err(CharacterError::Empty);
    }

    // VRM 0.x models look to the back.
    let turn = if vrm.is_some() { 180.0 } else { 0.0 } + placement.turn;
    let facing = Mat4::from_rotation_y(turn.to_radians());
    loader.bones_move(facing.transpose());
    let Loader {
        pieces,
        mut moves,
        bones,
        places,
        ..
    } = loader;

    let at = |(p, v): &(usize, u32)| {
        facing.transform_point3(Vec3::from(pieces[*p].vertices[*v as usize].position))
    };
    let moved = |m: Move, moves: &Moves| {
        let points: Vec<Vec3> = moves
            .get(&m)
            .into_iter()
            .flatten()
            .map(|(k, _)| at(k))
            .collect();
        points
    };
    let mut lids = moved(Move::BlinkLeft, &moves);
    lids.extend(moved(Move::BlinkRight, &moves));
    let eyes = bounds(lids.into_iter()).map(|(low, high)| (low + high) / 2.0);

    // The face: skin around moving eyelids or lips, else the whole head, else the whole model.
    // Pieces that move as a whole are lashes, lids or teeth.
    let mut moving = vec![std::collections::HashSet::new(); pieces.len()];
    for m in [Move::BlinkLeft, Move::BlinkRight, Move::Open] {
        for (p, v) in moves.get(&m).into_iter().flat_map(HashMap::keys) {
            moving[*p].insert(*v);
        }
    }
    let is_face: Vec<bool> = moving
        .iter()
        .zip(&pieces)
        .map(|(some, p)| !some.is_empty() && some.len() * 4 < p.vertices.len() * 3)
        .collect();
    let head_points = |faces: bool| {
        let parts = pieces
            .iter()
            .zip(&is_face)
            .filter(move |(_, f)| !faces || **f);
        let all = parts.flat_map(|(p, _)| &p.vertices).filter(|v| v.lag < 0.5);
        all.map(|v| facing.transform_point3(Vec3::from(v.position)))
    };
    let whole = bounds(head_points(false)).ok_or(CharacterError::Empty)?;
    let (low, high) = bounds(head_points(true))
        .filter(|(low, high)| high.x - low.x > 0.2 * (whole.1.x - whole.0.x))
        .unwrap_or(whole);
    let extent = high - low;
    let half = if bones.head.is_some() {
        extent.x / 2.0 / HALF_FACE
    } else {
        extent.max_element() / 2.0
    };
    if !(half.is_finite() && half > 1e-9) {
        return Err(unusable("it has no size"));
    }
    let mut middle = (low + high) / 2.0;
    if let Some(eyes) = eyes.filter(|e| bones.head.is_some() && (low.y..high.y).contains(&e.y)) {
        middle.x = eyes.x;
        middle.y = eyes.y - 0.15 * half;
    }
    let scale = placement.size.clamp(0.1, 10.0) / half;
    let place = Mat4::from_translation(Vec3::Y * placement.up.clamp(-10.0, 10.0))
        * Mat4::from_scale(Vec3::splat(scale))
        * Mat4::from_translation(-middle)
        * facing;
    let turn = Mat3::from_mat4(facing);

    // Whole moods: keep what they do to the mouth or the eyebrows.
    let talking: Vec<_> = moves
        .get(&Move::Open)
        .into_iter()
        .flat_map(HashMap::keys)
        .copied()
        .collect();
    let talking: std::collections::HashSet<_> = talking.into_iter().collect();
    let blinking: std::collections::HashSet<_> = [Move::BlinkLeft, Move::BlinkRight]
        .iter()
        .filter_map(|m| moves.get(m))
        .flat_map(HashMap::keys)
        .copied()
        .collect();
    let binds = read_binds(&glb, vrm, vrm1);
    for (m, points) in &mut moves {
        match binds.get(m).and_then(|b| b.first()).map(|b| b.only) {
            Some(Only::Mouth) => points.retain(|k, _| talking.contains(k)),
            Some(Only::Brows) => points.retain(|k, _| {
                !talking.contains(k) && !blinking.contains(k) && eyes.is_some_and(|e| at(k).y > e.y)
            }),
            _ => {}
        }
        // Shapes for both sides at once: each move takes its own side.
        let side = match m {
            Move::BlinkLeft | Move::BrowUpLeft | Move::BrowDownLeft => 1.0,
            Move::BlinkRight | Move::BrowUpRight | Move::BrowDownRight => -1.0,
            _ => 0.0,
        };
        if side != 0.0 {
            points.retain(|k, _| (at(k).x - middle.x) * side >= 0.0);
        }
        points.retain(|_, d| (*d * scale).length() > 1e-4 && d.is_finite());
    }
    moves.retain(|_, points| !points.is_empty());
    details.blinks = moves.contains_key(&Move::BlinkLeft);
    details.talks = moves.contains_key(&Move::Open);
    details.placed = bones.head.is_some();

    // Pictures in use, each once.
    let mut wanted: Vec<usize> = pieces.iter().filter_map(|p| p.look.texture).collect();
    wanted.sort_unstable();
    wanted.dedup();
    wanted.truncate(MAX_PICTURES);
    let most = if wanted.len() > 8 { 1024 } else { 2048 };
    let mut pictures = Vec::new();
    let mut number = HashMap::new();
    for i in wanted {
        if let Some(picture) = read_picture(&glb, i, most) {
            number.insert(i, pictures.len());
            pictures.push(picture);
        }
    }

    // Opaque parts first, then see-through ones in the order the model asks for.
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_key(|i| pieces[*i].look.order);
    let mut final_index = vec![0; pieces.len()];
    for (new, old) in order.iter().enumerate() {
        final_index[*old] = new;
    }
    let neck = bones
        .neck
        .or(bones.head)
        .and_then(|n| places.get(n))
        .map(|p| place.transform_point3(p.w_axis.truncate()));
    let mut slots: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    let mut parts = Vec::with_capacity(slots.len());
    for old in order {
        let Some(mut piece) = slots[old].take() else {
            continue;
        };
        for v in &mut piece.vertices {
            v.position = place.transform_point3(Vec3::from(v.position)).into();
            v.normal = (turn * Vec3::from(v.normal)).into();
        }
        let mut material = piece.look.material;
        material.picture = piece.look.texture.and_then(|t| number.get(&t)).copied();
        parts.push(Part {
            role: Role::Body,
            place: Mat4::IDENTITY,
            material,
            main: false,
            mesh: MeshData {
                vertices: piece.vertices,
                indices: piece.indices,
            },
        });
    }
    if parts
        .iter()
        .flat_map(|p| &p.mesh.vertices)
        .any(|v| !Vec3::from(v.position).is_finite())
    {
        return Err(unusable("the file is damaged"));
    }
    let moves = moves
        .into_iter()
        .map(|(m, points)| {
            let points = points
                .into_iter()
                .map(|((p, v), d)| (final_index[p], v, turn * d * scale));
            (m, points.collect())
        })
        .collect();
    Ok((
        CharacterData {
            parts,
            pictures,
            moves,
            imported: Some(Body {
                neck: neck.unwrap_or(Vec3::new(0.0, -1.0, 0.0)),
                fade: FADE,
            }),
        },
        details,
    ))
}
