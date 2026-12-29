//! Reading characters from GLB files.

use estream_gpu::{Material, MeshData, ModelPicture, ModelVertex, Toon};
use glam::{Mat4, Vec3};
use gltf::mesh::Mode;

#[derive(Debug, thiserror::Error)]
pub enum CharacterError {
    #[error("{0}")]
    Import(String),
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
    /// The wearer's left and right iris and pupil: move over the eye and close with it.
    IrisLeft,
    IrisRight,
    /// The wearer's left and right upper lashes: come down as the eye closes.
    LashLeft,
    LashRight,
    /// Shown instead of the wearer's left and right eye when it is closed.
    ShutLeft,
    ShutRight,
    /// The wearer's left and right eyebrow: move up and down.
    BrowLeft,
    BrowRight,
    /// Swings down with the mouth.
    Jaw,
    /// Lights that dim as the eye closes.
    LookLeft,
    LookRight,
    /// Lights that follow talking.
    Talk,
    /// The solid head behind an imported mask.
    Solid,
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
            "iris_l" => Self::IrisLeft,
            "iris_r" => Self::IrisRight,
            "lash_l" => Self::LashLeft,
            "lash_r" => Self::LashRight,
            "shut_l" => Self::ShutLeft,
            "shut_r" => Self::ShutRight,
            "brow_l" => Self::BrowLeft,
            "brow_r" => Self::BrowRight,
            "jaw" => Self::Jaw,
            "look_l" => Self::LookLeft,
            "look_r" => Self::LookRight,
            "talk" => Self::Talk,
            _ => Self::Body,
        }
    }
}

/// Something an imported face does by changing its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    /// Left and right are the character's own.
    BlinkLeft,
    BlinkRight,
    Open,
    Smile,
    Frown,
    Pucker,
    BrowUpLeft,
    BrowUpRight,
    BrowDownLeft,
    BrowDownRight,
    LookLeft,
    LookRight,
    LookUp,
    LookDown,
}

impl Move {
    pub(crate) const ALL: [Self; 14] = [
        Self::BlinkLeft,
        Self::BlinkRight,
        Self::Open,
        Self::Smile,
        Self::Frown,
        Self::Pucker,
        Self::BrowUpLeft,
        Self::BrowUpRight,
        Self::BrowDownLeft,
        Self::BrowDownRight,
        Self::LookLeft,
        Self::LookRight,
        Self::LookUp,
        Self::LookDown,
    ];
}

/// Points that a [`Move`] shifts: the part, the vertex in it, and how far.
pub type Shift = (usize, u32, Vec3);

/// What only an imported character has.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Where the body turns when the head does.
    pub neck: Vec3,
    /// Height below which the body fades out, and over what distance.
    pub fade: (f32, f32),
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
    pub pictures: Vec<ModelPicture>,
    pub moves: Vec<(Move, Vec<Shift>)>,
    /// Set for the user's own models. They may have holes, so masks get a solid head behind them.
    pub imported: Option<Body>,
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
    // How bright the shadow of a drawn surface is; it keeps more red and blue than green.
    let toon = extras.get("toon").map(|_| number(&extras, "toon"));
    let toon = toon.map(|s| Toon {
        shade: if s >= 1.0 {
            [r, g, b]
        } else {
            [
                r * (s + (1.0 - s) * 0.35),
                g * s * 0.9,
                b * (s + (1.0 - s) * 0.2),
            ]
        },
        shift: 0.15,
        hard: 0.93,
    });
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
        toon,
        ..Default::default()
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
                    .map(|(position, normal)| ModelVertex {
                        position,
                        normal,
                        ..Default::default()
                    })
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
        Ok(Self {
            parts,
            pictures: Vec::new(),
            moves: Vec::new(),
            imported: None,
        })
    }

    /// Radius around the origin that holds the whole character.
    pub fn radius(&self) -> f32 {
        self.radius_of(1.0)
    }

    /// The same without what follows the body more than `lag`.
    pub(crate) fn radius_of(&self, lag: f32) -> f32 {
        // What has faded out needs no room.
        let end = self.imported.map_or(f32::MIN, |b| b.fade.0 - b.fade.1);
        let far = |part: &Part| {
            let some = part.mesh.vertices.iter().filter(|v| v.lag <= lag);
            let at = |v: &ModelVertex| part.place.transform_point3(Vec3::from(v.position));
            let points = some.map(at).filter(|p| p.y >= end);
            points.map(Vec3::length).fold(0.0, f32::max)
        };
        self.parts.iter().map(far).fold(0.1, f32::max)
    }
}
