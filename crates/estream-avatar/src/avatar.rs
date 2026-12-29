//! Characters on the GPU, posed after a face.

use crate::character::{Body, CharacterData, Move, Part, Role, Shift};
use estream_face::FacePose;
use estream_gpu::{
    Alpha, GpuContext, Material, MeshData, Model, ModelRenderer, ModelScene, ModelVertex,
    ModelView, PartState,
};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use std::sync::Arc;

/// Pixels per unit of the character, for each pixel between the outer eye corners.
const PER_EYE_SPAN: f32 = 1.35;
/// How much of a character's unit surely hides what is behind it, at any turn.
const COVER: f32 = 0.86;
/// Distance of the virtual camera from the head, in units.
const CAMERA: f32 = 9.0;
/// Room for parts that move outwards.
const MARGIN: f32 = 1.06;
/// The jaw's hinge, and how far it swings in radians.
const HINGE: Vec3 = Vec3::new(0.0, -0.1, 0.1);
const SWING: f32 = 0.2;
/// Height of a closed mouth, relative to its shape in the file. Only a line is left.
const LIPS: f32 = 0.09;
/// Drawn eyes are closed below this.
const SHUT: f32 = 0.2;
/// How flat the arch of the lashes gets before the eye is closed.
const ARCH: f32 = 0.5;
/// How far eyebrows move, in units.
const BROWS: f32 = 0.13;
/// Radius and color of the solid head behind an imported mask, which may have holes. Larger than
/// [`COVER`], so it alone already hides the face.
const SOLID: f32 = 0.9;
const SOLID_COLOR: [f32; 3] = [0.02, 0.022, 0.03];
/// How much of the head's turn, nod and tilt the body takes part in.
const SWAY: Vec3 = Vec3::new(0.3, 0.12, 0.25);

/// What the user chose for the character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// 1 fits the head.
    pub size: f32,
    /// Main color (linear) instead of the character's own.
    pub color: Option<[f32; 3]>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            size: 1.0,
            color: None,
        }
    }
}

/// A character on the GPU.
#[derive(Debug)]
pub struct Character {
    model: Model,
    parts: Vec<(Role, Mat4, Material, bool)>,
    radius: f32,
    /// The same for the head alone.
    head_radius: f32,
    /// Half the width of an iris.
    iris: f32,
    /// Half the width of the mouth.
    mouth: f32,
    /// Set when the eyes are drawn: how high the lashes are over the lower edge of the eye.
    lash: Option<f32>,
    /// Color inside the mouth.
    inside: [f32; 3],
    /// An imported face: its vertices, from this number on, and what each move does to them.
    first: usize,
    face: Vec<ModelVertex>,
    moves: Vec<(Move, Vec<(u32, Vec3)>)>,
    imported: Option<Body>,
}

/// A ball around the origin.
fn ball(radius: f32) -> MeshData {
    let (n, h) = (32u32, 16u32);
    let mut mesh = MeshData::default();
    for j in 0..=h {
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let b = j as f32 / h as f32 * std::f32::consts::PI;
            let p = Vec3::new(b.sin() * a.sin(), b.cos(), b.sin() * a.cos());
            mesh.vertices.push(ModelVertex {
                position: (p * radius).into(),
                normal: p.into(),
                ..Default::default()
            });
            if i < n && j < h {
                let k = j * (n + 1) + i;
                let next = k + n + 1;
                mesh.indices.extend([k, next, k + 1, k + 1, next, next + 1]);
            }
        }
    }
    mesh
}

/// How far a move of an imported face has gone (0-1).
fn progress(m: Move, face: &FacePose) -> f32 {
    let e = &face.expression;
    let v = match m {
        Move::BlinkLeft => 1.0 - face.eye_left,
        Move::BlinkRight => 1.0 - face.eye_right,
        Move::Open => face.mouth * 0.9,
        Move::Smile => e.smile,
        Move::Frown => -e.smile,
        Move::Pucker => e.pucker,
        Move::BrowUpLeft => e.brow_left,
        Move::BrowUpRight => e.brow_right,
        Move::BrowDownLeft => -e.brow_left,
        Move::BrowDownRight => -e.brow_right,
        Move::LookLeft => e.look.x,
        Move::LookRight => -e.look.x,
        Move::LookUp => e.look.y,
        Move::LookDown => -e.look.y,
    };
    v.clamp(0.0, 1.0)
}

impl Character {
    pub fn new(gpu: &GpuContext, renderer: &ModelRenderer, mut data: CharacterData) -> Self {
        let (radius, head_radius) = (data.radius(), data.radius_of(0.5));
        if data.imported.is_some() {
            // Drawn first and behind everything: only seen where the model leaves a hole.
            let solid = Part {
                role: Role::Solid,
                place: Mat4::IDENTITY,
                material: Material {
                    color: SOLID_COLOR,
                    rough: 0.9,
                    alpha: Alpha::Blend(false),
                    ..Default::default()
                },
                main: false,
                mesh: ball(SOLID),
            };
            data.parts.insert(0, solid);
            let shifts = data.moves.iter_mut().flat_map(|(_, s)| s);
            shifts.for_each(|s| s.0 += 1);
        }
        let width = |p: &Part| {
            let far = p.mesh.vertices.iter().map(|v| v.position[0].abs());
            far.fold(0.0, f32::max) * p.place.x_axis.truncate().length()
        };
        let lashes = || data.parts.iter().filter(|p| p.role == Role::LashLeft);
        let lash = lashes()
            .flat_map(|p| p.mesh.vertices.iter().map(|v| v.position[1]))
            .reduce(f32::max);
        let mouths = || data.parts.iter().filter(|p| p.role.is_mouth());
        let mouth = mouths().map(width).fold(0.05, f32::max);
        let irises = || data.parts.iter().filter(|p| p.role == Role::IrisLeft);
        let iris = irises().map(width).fold(0.0, f32::max);
        let inside = mouths()
            .max_by(|a, b| width(a).total_cmp(&width(b)))
            .map_or([0.0; 3], |p| p.material.color);
        let (meshes, parts): (Vec<_>, _) = data
            .parts
            .into_iter()
            .map(|p| (p.mesh, (p.role, p.place, p.material, p.main)))
            .unzip();
        let model = Model::new(gpu, renderer, &meshes, &data.pictures);
        // From the first part that changes to the end of the last one.
        let changed = || data.moves.iter().flat_map(|(_, s)| s).map(|s| s.0);
        let (from, to) = (
            changed().min().unwrap_or(0),
            changed().max().map_or(0, |p| p + 1),
        );
        let first = model.first_vertex(from);
        let face = meshes.get(from..to).unwrap_or_default();
        let face: Vec<_> = face.iter().flat_map(|m| m.vertices.clone()).collect();
        let place = |s: Shift| {
            let at = model.first_vertex(s.0) - first + s.1 as usize;
            (at < face.len()).then_some((at as u32, s.2))
        };
        let moves = data.moves.into_iter();
        let moves = moves
            .map(|(m, s)| (m, s.into_iter().filter_map(place).collect()))
            .collect();
        Self {
            model,
            first,
            face,
            moves,
            imported: data.imported,
            head_radius,
            parts,
            radius,
            iris,
            mouth,
            lash,
            inside,
        }
    }

    /// The vertices of an imported face with this expression.
    fn expression(&self, face: &FacePose) -> Vec<ModelVertex> {
        let mut vertices = self.face.clone();
        for (m, shifts) in &self.moves {
            let far = progress(*m, face);
            if far > 0.0 {
                for (i, d) in shifts {
                    let p = &mut vertices[*i as usize].position;
                    *p = (Vec3::from(*p) + *d * far).into();
                }
            }
        }
        vertices
    }

    /// Where the body is: it hangs on the neck and turns a little with the head.
    fn body(&self, head: Quat) -> Mat4 {
        let Some(body) = self.imported else {
            return Mat4::IDENTITY;
        };
        let (yaw, pitch, roll) = head.to_euler(EulerRot::YXZ);
        let sway = Quat::from_euler(EulerRot::YXZ, yaw * SWAY.x, pitch * SWAY.y, roll * SWAY.z);
        Mat4::from_translation(head * body.neck)
            * Mat4::from_quat(sway)
            * Mat4::from_translation(-body.neck)
    }

    fn states(&self, face: &FacePose, look: &Look, mask: bool) -> impl Iterator<Item = PartState> {
        let head = Mat4::from_quat(face.head.rotation);
        let jaw = Mat4::from_translation(HINGE)
            * Mat4::from_quat(Quat::from_rotation_x(face.mouth * SWING))
            * Mat4::from_translation(-HINGE);
        let mood = face.expression;
        // Angry eyebrows also lean towards the nose. `side` is 1 for the left one.
        let brow = |raised: f32, side: f32| {
            Mat4::from_translation(Vec3::Y * BROWS * raised)
                * Mat4::from_rotation_z(0.3 * side * (-raised).max(0.0))
        };
        let brows = (brow(mood.brow_left, 1.0), brow(mood.brow_right, -1.0));
        let gaze = Mat4::from_translation((mood.look * self.iris * 0.55).extend(0.0));
        // A closed mouth is a line; smiling makes it wider and lifts its corners.
        let height = (LIPS + (1.2 - LIPS) * face.mouth).max(0.45 * mood.pucker);
        let wide = (1.0 + 0.22 * mood.smile - 0.12 * face.mouth - 0.4 * mood.pucker).max(0.5);
        let bend = move |role: Role| match role {
            Role::Mouth => 0.3 * mood.smile / self.mouth / height,
            Role::Grin => 0.3 * (0.8 + 0.4 * mood.smile) / self.mouth / height,
            _ => 0.0,
        };
        self.parts.iter().map(move |(role, place, material, main)| {
            let mut material = *material;
            let original = material.color;
            if let (true, Some(color)) = (*main, look.color) {
                material.color = color;
            }
            // How far a drawn eye is open. The others keep a thin line.
            let drawn = |open: f32| ((open - SHUT) / (0.9 - SHUT)).clamp(0.0, 1.0);
            let squash = |y: f32, z: f32| *place * Mat4::from_scale(Vec3::new(1.0, y, z));
            // Closed eyes also sink in, or they would stick out from the side.
            let eye = |open: f32| match self.lash {
                Some(_) => squash(drawn(open).max(0.01), 1.0),
                None => squash(0.08 + 0.92 * open, 0.3 + 0.7 * open),
            };
            let open = match role {
                Role::EyeLeft | Role::IrisLeft | Role::LashLeft | Role::ShutLeft => face.eye_left,
                Role::EyeRight | Role::IrisRight | Role::LashRight | Role::ShutRight => {
                    face.eye_right
                }
                _ => 1.0,
            };
            let mut light = 1.0;
            let local = match role {
                Role::Body | Role::Solid | Role::ShutLeft | Role::ShutRight => *place,
                Role::EyeLeft | Role::EyeRight => eye(open),
                Role::LashLeft | Role::LashRight => {
                    // On the upper edge of the eye, but never as flat.
                    let open = drawn(open);
                    let high = ARCH + (1.0 - ARCH) * open;
                    let down = self.lash.unwrap_or(0.0) * (open - high);
                    *place
                        * Mat4::from_translation(Vec3::Y * down)
                        * Mat4::from_scale(Vec3::new(1.0, high, 1.0))
                }
                Role::Mouth | Role::Grin => *place * Mat4::from_scale(Vec3::new(wide, height, 1.0)),
                Role::Vent => squash(0.4 + 0.8 * face.mouth, 1.0),
                // Around their own place, which only moves.
                Role::BrowLeft => *place * brows.0,
                Role::BrowRight => *place * brows.1,
                Role::IrisLeft | Role::IrisRight => eye(open) * gaze,
                Role::Jaw => jaw * *place,
                Role::LookLeft | Role::LookRight | Role::Talk => {
                    light = match role {
                        Role::LookLeft => 0.04 + 0.96 * face.eye_left,
                        Role::LookRight => 0.04 + 0.96 * face.eye_right,
                        _ => 0.3 + 1.7 * face.mouth,
                    };
                    *place
                }
            };
            if role.is_mouth() {
                // Teeth and tongue disappear behind closed lips.
                let seen = (face.mouth * 5.0).min(1.0);
                for (c, dark) in material.color.iter_mut().zip(self.inside) {
                    *c = dark + (*c - dark) * seen;
                }
            }
            material.glow = material.glow.map(|g| g * light);
            if light < 1.0 {
                // A lamp that is off is dark, not a bright surface.
                material.color = material.color.map(|c| c * (0.2 + 0.8 * light));
            }
            if let Some(toon) = &mut material.toon {
                // The shadow changes along with the color.
                for ((s, new), old) in toon.shade.iter_mut().zip(material.color).zip(original) {
                    *s = if old > 0.0 { *s * new / old } else { new };
                }
            }
            let shut = self.lash.is_some() && drawn(open) == 0.0;
            let hidden = match role {
                Role::Solid => !mask,
                Role::ShutLeft | Role::ShutRight => !shut,
                _ => shut,
            };
            PartState {
                transform: head * local,
                material,
                bend: bend(*role),
                hidden,
            }
        })
    }
}

/// Draws a character for one camera.
#[derive(Debug)]
pub struct Avatar {
    scene: ModelScene,
    character: Arc<Character>,
    states: Vec<PartState>,
}

impl Avatar {
    pub fn new(gpu: &GpuContext, renderer: Arc<ModelRenderer>, character: Arc<Character>) -> Self {
        Self {
            scene: ModelScene::new(gpu, renderer),
            character,
            states: Vec::new(),
        }
    }

    pub fn set_character(&mut self, character: Arc<Character>) {
        self.character = character;
    }

    /// Draws the character over the face, on `background` (the picture the face was found in) or on
    /// transparent. `output` shows the same picture, `size` pixels large in the face's coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        face: &FacePose,
        look: &Look,
        background: Option<&wgpu::BindGroup>,
        output: &wgpu::TextureView,
        size: Vec2,
    ) {
        let head = &face.head;
        // Never smaller than the face, also when the size setting asks for it.
        let unit = (head.eye_span * PER_EYE_SPAN * look.size).max(head.radius / COVER);
        // The whole character fits in the picture at any turn.
        let mask = background.is_some();
        let radius = MARGIN
            * match (self.character.imported, mask) {
                (Some(_), true) => self.character.head_radius.max(SOLID),
                // The body sways.
                (Some(_), false) => self.character.radius * 1.1,
                (None, _) => self.character.radius,
            };
        let distance = CAMERA.max(radius * 2.0);
        let half = radius * distance / (distance * distance - radius * radius).sqrt();
        // Nothing past the farthest edge of the picture: large bodies would only get blurry.
        let far = head.center.max(size - head.center).max_element() / unit;
        let half = half.min(far.max(1.0));
        let projection = glam::camera::rh::proj::directx::perspective(
            2.0 * (half / distance).atan(),
            1.0,
            distance - radius,
            distance + radius,
        );
        let eye = Vec3::new(0.0, 0.0, distance);
        let view = Mat4::from_translation(-eye);

        self.states.clear();
        self.states.extend(self.character.states(face, look, mask));
        let changed = self.character.expression(face);
        self.scene
            .change_vertices(gpu, self.character.first, &changed);
        self.scene.draw(
            gpu,
            encoder,
            &self.character.model,
            &self.states,
            ModelView {
                view_proj: projection * view,
                eye,
                body: self.character.body(head.rotation),
                head_only: mask,
                fade: self.character.imported.map(|b| b.fade),
            },
            2.0 * half * unit,
        );
        let corner = (head.center - half * unit) / size;
        let extent = Vec2::splat(2.0 * half * unit) / size;
        let rect = [corner.x, corner.y, extent.x, extent.y];
        self.scene.place(gpu, encoder, background, rect, output);
    }
}
