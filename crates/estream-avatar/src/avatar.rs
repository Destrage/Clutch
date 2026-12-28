//! Characters on the GPU, posed after a face.

use crate::character::{CharacterData, Part, Role};
use estream_face::FacePose;
use estream_gpu::{GpuContext, Material, Model, ModelRenderer, ModelScene, PartState};
use glam::{Mat4, Quat, Vec2, Vec3};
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
/// How far eyebrows move, in units.
const BROWS: f32 = 0.13;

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
    /// Half the width of the mouth.
    mouth: f32,
    /// Color inside the mouth.
    inside: [f32; 3],
}

impl Character {
    pub fn new(gpu: &GpuContext, data: CharacterData) -> Self {
        let radius = data.radius();
        let width = |p: &Part| {
            let far = p.mesh.vertices.iter().map(|v| v.position[0].abs());
            far.fold(0.0, f32::max) * p.place.x_axis.truncate().length()
        };
        let mouths = || data.parts.iter().filter(|p| p.role.is_mouth());
        let mouth = mouths().map(width).fold(0.05, f32::max);
        let inside = mouths()
            .max_by(|a, b| width(a).total_cmp(&width(b)))
            .map_or([0.0; 3], |p| p.material.color);
        let (meshes, parts): (Vec<_>, _) = data
            .parts
            .into_iter()
            .map(|p| (p.mesh, (p.role, p.place, p.material, p.main)))
            .unzip();
        Self {
            model: Model::new(gpu, &meshes),
            parts,
            radius,
            mouth,
            inside,
        }
    }

    fn states(&self, face: &FacePose, look: &Look) -> impl Iterator<Item = PartState> {
        let head = Mat4::from_quat(face.head.rotation);
        let jaw = Mat4::from_translation(HINGE)
            * Mat4::from_quat(Quat::from_rotation_x(face.mouth * SWING))
            * Mat4::from_translation(-HINGE);
        // A closed mouth is a line; smiling makes it wider and lifts its corners.
        let height = LIPS + (1.2 - LIPS) * face.mouth;
        let wide = (1.0 + 0.22 * face.smile - 0.12 * face.mouth).max(0.6);
        let bend = move |role: Role| match role {
            Role::Mouth => 0.3 * face.smile / self.mouth / height,
            Role::Grin => 0.3 * (0.8 + 0.4 * face.smile) / self.mouth / height,
            _ => 0.0,
        };
        self.parts.iter().map(move |(role, place, material, main)| {
            let mut material = *material;
            if let (true, Some(color)) = (*main, look.color) {
                material.color = color;
            }
            let squash = |y: f32, z: f32| *place * Mat4::from_scale(Vec3::new(1.0, y, z));
            // Closed eyes also sink in, or they would stick out from the side.
            let eye = |open: f32| squash(0.08 + 0.92 * open, 0.3 + 0.7 * open);
            let mut light = 1.0;
            let local = match role {
                Role::Body => *place,
                Role::EyeLeft => eye(face.eye_left),
                Role::EyeRight => eye(face.eye_right),
                Role::Mouth | Role::Grin => *place * Mat4::from_scale(Vec3::new(wide, height, 1.0)),
                Role::Vent => squash(0.4 + 0.8 * face.mouth, 1.0),
                Role::Brow => Mat4::from_translation(Vec3::Y * BROWS * face.brows) * *place,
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
            PartState {
                transform: head * local,
                material,
                bend: bend(*role),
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
        let radius = self.character.radius * MARGIN;
        let distance = CAMERA.max(radius * 2.0);
        let half = radius * distance / (distance * distance - radius * radius).sqrt();
        let projection = glam::camera::rh::proj::directx::perspective(
            2.0 * (half / distance).atan(),
            1.0,
            distance - radius,
            distance + radius,
        );
        let eye = Vec3::new(0.0, 0.0, distance);
        let view = Mat4::from_translation(-eye);

        self.states.clear();
        self.states.extend(self.character.states(face, look));
        self.scene.draw(
            gpu,
            encoder,
            &self.character.model,
            &self.states,
            (projection * view, eye),
            2.0 * half * unit,
        );
        let corner = (head.center - half * unit) / size;
        let extent = Vec2::splat(2.0 * half * unit) / size;
        let rect = [corner.x, corner.y, extent.x, extent.y];
        self.scene.place(gpu, encoder, background, rect, output);
    }
}
