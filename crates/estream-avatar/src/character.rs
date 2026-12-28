//! Reading characters from GLB files.

use estream_gpu::{Material, MeshData, ModelVertex};
use glam::{Mat4, Vec3};
use gltf::mesh::Mode;

#[derive(Debug, thiserror::Error)]
pub enum CharacterError {
    #[error("not a usable GLB file: {0}")]
    File(#[from] gltf::Error),
    #[error("the file has no shapes to show")]
    Empty,
}

/// What a part does when the face moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Follows the head only.
    Body,
    /// The wearer's left and right eye: squashed as it closes.
    EyeLeft,
    EyeRight,
    /// Opens with the mouth.
    Mouth,
    /// A mouth that smiles by itself.
    Grin,
    /// Slots in a helmet: open a little with the mouth and never close.
    Vent,
    /// Eyebrows: move up and down.
    Brow,
    /// Swings down with the mouth.
    Jaw,
    /// Lights that dim as the eye closes.
    LookLeft,
    LookRight,
    /// Lights that follow talking.
    Talk,
}

impl Role {
    pub(crate) fn is_mouth(self) -> bool {
        matches!(self, Self::Mouth | Self::Grin)
    }

    /// Nodes are named `role|material`; anything else belongs to the body.
    fn of(node: &str) -> Self {
        match node.split('|').next().unwrap_or_default() {
            "eye_l" => Self::EyeLeft,
            "eye_r" => Self::EyeRight,
            "mouth" => Self::Mouth,
            "grin" => Self::Grin,
            "vent" => Self::Vent,
            "brow" => Self::Brow,
            "jaw" => Self::Jaw,
            "look_l" => Self::LookLeft,
            "look_r" => Self::LookRight,
            "talk" => Self::Talk,
            _ => Self::Body,
        }
    }
}

/// One shape of a character.
#[derive(Clone, Debug)]
pub struct Part {
    pub role: Role,
    /// Where the part sits; its moves happen around this point.
    pub place: Mat4,
    pub material: Material,
    /// Takes the color the user picks.
    pub main: bool,
    pub mesh: MeshData,
}

/// A character in memory: a head around the origin, y up, facing +z, about 2 units wide.
#[derive(Clone, Debug)]
pub struct CharacterData {
    pub parts: Vec<Part>,
}

fn number(extras: &serde_json::Value, key: &str) -> f32 {
    extras.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32
}

fn read_material(source: &gltf::Material<'_>) -> (Material, bool) {
    let extras: serde_json::Value = source
        .extras()
        .as_ref()
        .and_then(|raw| serde_json::from_str(raw.get()).ok())
        .unwrap_or_default();
    let pbr = source.pbr_metallic_roughness();
    let [r, g, b, _] = pbr.base_color_factor();
    let glow = number(&extras, "glow");
    let mut emitted = source.emissive_factor();
    for (e, c) in emitted.iter_mut().zip([r, g, b]) {
        *e += c * glow;
    }
    let mut wear_color = [0.0; 3];
    if let Some(list) = extras.get("wear_color").and_then(|v| v.as_array()) {
        for (c, v) in wear_color.iter_mut().zip(list) {
            *c = v.as_f64().unwrap_or(0.0) as f32;
        }
    }
    let material = Material {
        color: [r, g, b],
        metal: pbr.metallic_factor(),
        rough: pbr.roughness_factor(),
        coat: number(&extras, "coat"),
        glow: emitted,
        wear_color,
        wear: number(&extras, "wear"),
        bump: number(&extras, "bump"),
        bump_scale: number(&extras, "bump_scale"),
    };
    (material, number(&extras, "main") > 0.0)
}

impl CharacterData {
    pub fn from_glb(bytes: &[u8]) -> Result<Self, CharacterError> {
        let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(bytes)?;
        let mut parts = Vec::new();
        for node in document.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            for primitive in mesh.primitives().filter(|p| p.mode() == Mode::Triangles) {
                let reader = primitive.reader(|buffer| match buffer.source() {
                    gltf::buffer::Source::Bin => blob.as_deref(),
                    gltf::buffer::Source::Uri(_) => None,
                });
                let (Some(positions), Some(normals)) =
                    (reader.read_positions(), reader.read_normals())
                else {
                    continue;
                };
                let vertices: Vec<_> = positions
                    .zip(normals)
                    .map(|(position, normal)| ModelVertex { position, normal })
                    .collect();
                let indices = match reader.read_indices() {
                    Some(indices) => indices.into_u32().collect(),
                    None => (0..vertices.len() as u32).collect(),
                };
                let (material, main) = read_material(&primitive.material());
                parts.push(Part {
                    role: Role::of(node.name().unwrap_or_default()),
                    place: Mat4::from_cols_array_2d(&node.transform().matrix()),
                    material,
                    main,
                    mesh: MeshData { vertices, indices },
                });
            }
        }
        if parts.is_empty() {
            return Err(CharacterError::Empty);
        }
        Ok(Self { parts })
    }

    /// Radius around the origin that holds the whole character.
    pub fn radius(&self) -> f32 {
        let far = |part: &Part| {
            let at = |v: &ModelVertex| part.place.transform_point3(Vec3::from(v.position)).length();
            part.mesh.vertices.iter().map(at).fold(0.0, f32::max)
        };
        self.parts.iter().map(far).fold(0.1, f32::max)
    }
}
