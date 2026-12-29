//! The camera's avatar: shows a character instead of the camera picture, or as a mask on it.
//!
//! The rule here is that a camera picture is never handed out without the face in it being found and
//! covered. [`Cover`] therefore keeps the picture to itself ([`Cover::frame`] only knows the finished
//! one), pairs each picture with the face found in that same picture, and falls back to the
//! character on a plain card whenever there is no such pair: while loading, when tracking fails,
//! when the face is lost, and when tracking is too slow. A camera source with an avatar must
//! only show what comes from here.

use estream_avatar::{
    Avatar, BUILT_IN, BuiltIn, Character, CharacterData, Library, Look, Own, Style, is_own,
    own_characters, revision,
};
use estream_core::{Rgba8, Size, Timestamp, color::srgb_to_linear};
use estream_engine::{PropKind, Property, SelectOption, SourceContext, SourceFrame, SourceStatus};
use estream_face::{FacePose, FaceWorker, Frame, HeadPose, TrackedFrame, WorkerState};
use estream_gpu::{
    GpuContext, MODEL_OUTPUT_FORMAT, ModelRenderer, Nv12Frame, YuvConverter, YuvMatrix,
    upload_texture, wgpu,
};
use glam::{Quat, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// How long the last covered picture stays when the face is lost.
const HOLD: Duration = Duration::from_millis(500);
/// How long a character takes between its resting place and the face.
const EASE: f32 = 0.4;
/// The first one, and in place of one this version does not have.
const DEFAULT_CHARACTER: &str = "knight";
/// Behind the character while there is no covered picture (sRGB).
const CARD: [u8; 4] = [38, 41, 51, 255];
const DEFAULT_COLOR: Rgba8 = Rgba8::new(90, 160, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Only the character, on transparent.
    Avatar,
    /// The camera picture with the character over the face.
    Mask,
}

/// The button that opens the user's characters. The app acts on it, not the camera.
pub const LIBRARY_BUTTON: &str = "avatar_library";

/// A character to load.
#[derive(Clone, Debug, PartialEq)]
enum Chosen {
    BuiltIn(&'static str),
    Own(Own),
}

impl Chosen {
    fn load(&self) -> Result<CharacterData, String> {
        match self {
            Self::BuiltIn(id) => BuiltIn::find(id)
                .unwrap_or(&BUILT_IN[0])
                .load()
                .map_err(|e| e.to_string()),
            Self::Own(own) => Library::open()
                .ok_or("your characters weren't found")?
                .load(own),
        }
    }
}

/// The avatar part of a camera's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoverSettings {
    avatar: String,
    character: String,
    avatar_recolor: bool,
    avatar_color: Rgba8,
    avatar_size: f32,
}

impl Default for CoverSettings {
    fn default() -> Self {
        Self {
            avatar: "off".into(),
            character: DEFAULT_CHARACTER.into(),
            avatar_recolor: false,
            avatar_color: DEFAULT_COLOR,
            avatar_size: 1.0,
        }
    }
}

impl CoverSettings {
    /// `None` shows the plain camera. A choice this version doesn't know (from a newer one) hides it.
    pub fn mode(&self) -> Option<Mode> {
        match self.avatar.as_str() {
            off if !crate::camera::is_avatar(off) => None,
            "mask" => Some(Mode::Mask),
            _ => Some(Mode::Avatar),
        }
    }

    /// The chosen character, or the default one if it is gone or this version doesn't have it.
    fn chosen(&self) -> Chosen {
        if is_own(&self.character)
            && let Some(own) = own_characters().iter().find(|o| o.id == self.character)
        {
            return Chosen::Own(own.clone());
        }
        Chosen::BuiltIn(BuiltIn::find(&self.character).map_or(DEFAULT_CHARACTER, |c| c.id))
    }

    fn look(&self) -> Look {
        let c = self.avatar_color;
        let linear = |v: u8| srgb_to_linear(f32::from(v) / 255.0);
        Look {
            size: self.avatar_size.clamp(0.5, 2.0),
            color: self.avatar_recolor.then(|| [c.r, c.g, c.b].map(linear)),
        }
    }

    /// The settings to show, or all of them (`every`) to check a change against.
    pub fn properties(&self, every: bool) -> Vec<Property> {
        let mode = self.mode();
        let mut list = vec![
            Property::select(
                "avatar",
                "Avatar",
                vec![
                    SelectOption::new("off", "Off"),
                    SelectOption::new("avatar", "Avatar only"),
                    SelectOption::new("mask", "Mask on my face"),
                ],
                "off",
            )
            .hint(match mode {
                None => "Show a 3D character that moves with you instead of your face.",
                Some(Mode::Avatar) => {
                    "Only the character is shown. Your camera picture never leaves this PC."
                }
                Some(Mode::Mask) => {
                    "Covers one face. Your hair and body, your room and other people stay \
                     visible. For full privacy choose Avatar only."
                }
            }),
        ];
        if mode.is_none() && !every {
            return list;
        }
        let own = own_characters();
        let mut characters: Vec<_> = own
            .iter()
            .map(|o| SelectOption::new(o.id.as_str(), format!("{} (yours)", o.name)))
            .collect();
        if is_own(&self.character) && !own.iter().any(|o| o.id == self.character) {
            characters.push(SelectOption::new(
                self.character.as_str(),
                "Not on this PC (Knight is shown)",
            ));
        }
        characters.extend(BUILT_IN.iter().map(|c| {
            SelectOption::new(
                c.id,
                match c.style {
                    Style::Cartoon => c.name.to_owned(),
                    Style::Realistic => format!("{} (realistic)", c.name),
                    Style::Anime => format!("{} (anime)", c.name),
                },
            )
        }));
        let color = serde_json::to_value(DEFAULT_COLOR).unwrap_or_default();
        list.extend([
            Property::select("character", "Character", characters, DEFAULT_CHARACTER),
            Property::new(
                LIBRARY_BUTTON,
                "",
                PropKind::Button {
                    text: "My characters…".into(),
                },
                0,
            )
            .hint("Create your own, or import a VRM or GLB file."),
            Property::float("avatar_size", "Size", 0.8, 1.6, 0.05, 1.0).hint(match mode {
                Some(Mode::Mask) => "Never smaller than your face.",
                _ => "",
            }),
            Property::bool("avatar_recolor", "Change color", false),
            Property::new("avatar_color", "Main color", PropKind::Color, color)
                .when("avatar_recolor"),
        ]);
        list
    }
}

/// What [`Cover`] needs from face tracking (replaced in tests).
trait Tracking: Send {
    fn state(&self) -> WorkerState;
    fn buffer(&self) -> Vec<u8>;
    fn submit(&self, frame: Frame);
    fn take(&self) -> Option<TrackedFrame>;
    fn recycle(&self, frame: Frame);
}

impl Tracking for FaceWorker {
    fn state(&self) -> WorkerState {
        FaceWorker::state(self)
    }
    fn buffer(&self) -> Vec<u8> {
        FaceWorker::buffer(self)
    }
    fn submit(&self, frame: Frame) {
        FaceWorker::submit(self, frame);
    }
    fn take(&self) -> Option<TrackedFrame> {
        FaceWorker::take(self)
    }
    fn recycle(&self, frame: Frame) {
        FaceWorker::recycle(self, frame);
    }
}

/// A camera picture as it comes from the camera.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub matrix: YuvMatrix,
    pub full_range: bool,
}

type Loaded = Result<(Arc<ModelRenderer>, Arc<Character>), String>;

/// The camera picture. It must only ever be drawn with the pose found in it on top.
struct Raw {
    frame: Nv12Frame,
    binding: wgpu::BindGroup,
    /// The face in the picture `frame` holds now.
    face: Option<FacePose>,
}

struct Output {
    size: (u32, u32),
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
}

/// What the output holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// Nothing that may be shown.
    Nothing,
    /// The character over the face in the camera picture.
    Covered,
    /// The character on the card.
    Card,
    /// The character on transparent.
    Character,
}

pub struct Cover {
    mode: Mode,
    settings: CoverSettings,
    tracking: Box<dyn Tracking>,
    /// What is shown or loading, and the state of the user's characters it was looked up in.
    chosen: Chosen,
    revision: u64,
    loading: Option<mpsc::Receiver<Loaded>>,
    load_error: Option<String>,
    renderer: Option<Arc<ModelRenderer>>,
    avatar: Option<Avatar>,
    converter: Arc<YuvConverter>,
    raw: Option<Raw>,
    card: wgpu::BindGroup,
    output: Option<Output>,
    shown: Shown,
    /// The look or character changed since the last drawing.
    dirty: bool,
    /// Size of the camera's pictures.
    size: Option<(u32, u32)>,
    started: Instant,
    submitted: Option<Instant>,
    /// When a face was last found.
    found: Option<Instant>,
    /// Avatar only: where the face was last, and how far the character went there from its
    /// resting place (0-1).
    face: Option<FacePose>,
    follow: f32,
    ticked: Option<Instant>,
}

/// Loads a character, and the renderer the first time, away from the video thread.
fn load(
    ctx: &SourceContext<'_>,
    renderer: Option<Arc<ModelRenderer>>,
    character: Chosen,
) -> Result<mpsc::Receiver<Loaded>, String> {
    let (gpu, bindings) = (ctx.gpu.clone(), ctx.compositor.source_bindings());
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("estream-avatar".into())
        .spawn(move || {
            let loaded = character.load().map(|data| {
                let renderer = renderer.unwrap_or_else(|| ModelRenderer::new(&gpu, &bindings));
                let character = Arc::new(Character::new(&gpu, &renderer, data));
                (renderer, character)
            });
            let _ = send.send(loaded);
        })
        .map(|_| receive)
        .map_err(|e| e.to_string())
}

/// Where a character is without a face to follow.
fn resting(size: Vec2) -> FacePose {
    FacePose {
        head: HeadPose {
            center: size * Vec2::new(0.5, 0.52),
            eye_span: size.y * 0.18,
            radius: 0.0,
            rotation: Quat::IDENTITY,
        },
        eye_left: 1.0,
        eye_right: 1.0,
        mouth: 0.0,
        expression: Default::default(),
    }
}

fn between(a: &FacePose, b: &FacePose, t: f32) -> FacePose {
    let t = t * t * (3.0 - 2.0 * t);
    let mix = |a: f32, b: f32| a + (b - a) * t;
    FacePose {
        head: HeadPose {
            center: a.head.center.lerp(b.head.center, t),
            eye_span: mix(a.head.eye_span, b.head.eye_span),
            radius: mix(a.head.radius, b.head.radius),
            rotation: a.head.rotation.slerp(b.head.rotation, t),
        },
        eye_left: mix(a.eye_left, b.eye_left),
        eye_right: mix(a.eye_right, b.eye_right),
        mouth: mix(a.mouth, b.mouth),
        expression: a.expression.lerp(&b.expression, t),
    }
}

impl Cover {
    fn new(ctx: &SourceContext<'_>, settings: &CoverSettings, mode: Mode) -> Self {
        Self::with_tracking(ctx, settings, mode, Box::new(FaceWorker::spawn()))
    }

    fn with_tracking(
        ctx: &SourceContext<'_>,
        settings: &CoverSettings,
        mode: Mode,
        tracking: Box<dyn Tracking>,
    ) -> Self {
        let card = upload_texture(
            ctx.gpu,
            "avatar card",
            1,
            1,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &CARD,
        );
        let mut cover = Self {
            mode,
            settings: settings.clone(),
            tracking,
            chosen: settings.chosen(),
            revision: revision(),
            loading: None,
            load_error: None,
            renderer: None,
            avatar: None,
            converter: YuvConverter::new(ctx.gpu),
            raw: None,
            card: ctx
                .compositor
                .create_source_binding(ctx.gpu, &card.create_view(&Default::default())),
            output: None,
            shown: Shown::Nothing,
            dirty: false,
            size: None,
            started: Instant::now(),
            submitted: None,
            found: None,
            face: None,
            follow: 0.0,
            ticked: None,
        };
        cover.load(ctx);
        cover
    }

    fn load(&mut self, ctx: &SourceContext<'_>) {
        match load(ctx, self.renderer.clone(), self.chosen.clone()) {
            Ok(receive) => self.loading = Some(receive),
            Err(e) => self.load_error = Some(e),
        }
    }

    /// Brings `cover` in line with changed settings.
    pub fn apply(
        cover: &mut Option<Self>,
        ctx: &SourceContext<'_>,
        old: &CoverSettings,
        new: &CoverSettings,
    ) {
        match (new.mode(), cover) {
            (None, cover) => *cover = None,
            (Some(mode), Some(cover)) if old != new => cover.update(ctx, new, mode),
            (Some(_), Some(_)) => {}
            (Some(mode), cover) => *cover = Some(Self::new(ctx, new, mode)),
        }
    }

    fn update(&mut self, ctx: &SourceContext<'_>, settings: &CoverSettings, mode: Mode) {
        self.settings = settings.clone();
        self.dirty = true;
        if mode != self.mode {
            self.mode = mode;
            // What is shown now belongs to the other mode, and so does the last face.
            self.shown = Shown::Nothing;
            self.raw = None;
            self.found = None;
            self.face = None;
            self.follow = 0.0;
        }
        self.choose(ctx);
    }

    /// Loads another character if a different one is wanted now, or the user changed theirs. The
    /// old one stays until the new one is ready.
    fn choose(&mut self, ctx: &SourceContext<'_>) {
        self.revision = revision();
        let chosen = self.settings.chosen();
        if chosen != self.chosen {
            self.chosen = chosen;
            self.load(ctx);
        }
    }

    /// Hands over the newest camera picture. It comes back out covered, or not at all.
    pub fn submit(&mut self, picture: Picture<'_>, at: Instant) {
        self.size = Some((picture.width & !1, picture.height & !1));
        self.submitted = Some(at);
        let mut data = self.tracking.buffer();
        data.extend_from_slice(picture.data);
        self.tracking.submit(Frame {
            data,
            width: picture.width,
            height: picture.height,
            stride: picture.stride,
            bt709: picture.matrix == YuvMatrix::Bt709,
            full_range: picture.full_range,
            time: Timestamp(at.saturating_duration_since(self.started).as_nanos() as _),
        });
    }

    fn receive(&mut self, gpu: &GpuContext) {
        let Some(loaded) = self.loading.as_ref().map(mpsc::Receiver::try_recv) else {
            return;
        };
        let loaded = match loaded {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("loading stopped".into()),
            Ok(loaded) => loaded,
        };
        self.loading = None;
        match loaded {
            Ok((renderer, character)) => {
                match &mut self.avatar {
                    Some(avatar) => avatar.set_character(character),
                    None => self.avatar = Some(Avatar::new(gpu, renderer.clone(), character)),
                }
                self.renderer = Some(renderer);
                self.load_error = None;
                self.dirty = true;
            }
            Err(e) => {
                tracing::error!(error = %e, "avatar character couldn't load");
                self.load_error = Some(e);
            }
        }
    }

    pub fn tick(
        &mut self,
        ctx: &SourceContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        now: Instant,
    ) {
        if revision() != self.revision {
            self.choose(ctx);
        }
        self.receive(ctx.gpu);
        let dt = self
            .ticked
            .replace(now)
            .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32());
        let tracked = self.tracking.take();
        if self.avatar.is_none() {
            if let Some(t) = tracked {
                self.tracking.recycle(t.frame);
            }
            return;
        }
        match self.mode {
            Mode::Mask => self.tick_mask(ctx, encoder, tracked, now),
            Mode::Avatar => self.tick_avatar(ctx, encoder, tracked, now, dt),
        }
    }

    fn recent(&self, time: Option<Instant>, now: Instant) -> bool {
        time.is_some_and(|t| now.saturating_duration_since(t) < HOLD)
    }

    fn tick_mask(
        &mut self,
        ctx: &SourceContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        tracked: Option<TrackedFrame>,
        now: Instant,
    ) {
        if let Some(TrackedFrame { frame, face }) = tracked {
            if let Some(face) = &face {
                self.set_raw(ctx, encoder, &frame, face.covering_pose());
                self.found = Some(now);
                self.dirty = true;
            }
            self.tracking.recycle(frame);
        }
        // Without new pictures (the camera dropped out), the last covered one stays.
        let hold = self.recent(self.found, now)
            || (self.shown == Shown::Covered && !self.recent(self.submitted, now));
        let raw = self.raw.as_ref().filter(|_| hold);
        if let Some((raw, face)) = raw.and_then(|r| Some((r, r.face?))) {
            if self.dirty || self.shown != Shown::Covered {
                let size = (raw.frame.width, raw.frame.height);
                let back = raw.binding.clone();
                self.draw(ctx, encoder, &face, Some(&back), size);
                self.shown = Shown::Covered;
            }
        } else if let Some(size) = self.size {
            let resized = self.output.as_ref().is_none_or(|o| o.size != size);
            if self.dirty || resized || self.shown != Shown::Card {
                let face = resting(Vec2::new(size.0 as f32, size.1 as f32));
                let card = self.card.clone();
                self.draw(ctx, encoder, &face, Some(&card), size);
                self.shown = Shown::Card;
            }
        }
    }

    fn tick_avatar(
        &mut self,
        ctx: &SourceContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        tracked: Option<TrackedFrame>,
        now: Instant,
        dt: f32,
    ) {
        // Only the pose is used: the camera picture doesn't even reach the GPU.
        if let Some(TrackedFrame { frame, face }) = tracked {
            self.tracking.recycle(frame);
            if let Some(face) = face {
                let mut pose = face.pose;
                // There is no picture to cover, so the size follows the head alone, which is
                // steadier than its outline.
                pose.head.radius = 0.0;
                self.face = Some(pose);
                self.found = Some(now);
                self.dirty = true;
            }
        }
        let Some(size) = self.size else { return };
        let target = if self.recent(self.found, now) {
            1.0
        } else {
            0.0
        };
        let step = (dt / EASE).min(1.0);
        let follow = self.follow + (target - self.follow).clamp(-step, step);
        let resized = self.output.as_ref().is_none_or(|o| o.size != size);
        if !self.dirty && !resized && follow == self.follow && self.shown == Shown::Character {
            return;
        }
        self.follow = follow;
        let rest = resting(Vec2::new(size.0 as f32, size.1 as f32));
        let face = self
            .face
            .as_ref()
            .map_or(rest, |face| between(&rest, face, follow));
        self.draw(ctx, encoder, &face, None, size);
        self.shown = Shown::Character;
    }

    fn set_raw(
        &mut self,
        ctx: &SourceContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        face: FacePose,
    ) {
        let (w, h) = (frame.width & !1, frame.height & !1);
        let fits = |r: &Raw| (r.frame.width, r.frame.height) == (w, h);
        if !self.raw.as_ref().is_some_and(fits) {
            let texture = self
                .converter
                .create_frame(ctx.gpu, frame.width, frame.height);
            let view = texture.output.create_view(&Default::default());
            self.raw = Some(Raw {
                binding: ctx.compositor.create_source_binding(ctx.gpu, &view),
                frame: texture,
                face: None,
            });
        }
        if let Some(raw) = &mut self.raw {
            let matrix = if frame.bt709 {
                YuvMatrix::Bt709
            } else {
                YuvMatrix::Bt601
            };
            raw.frame
                .upload(ctx.gpu, &frame.data, frame.stride, matrix, frame.full_range);
            raw.frame.convert(&self.converter, encoder);
            raw.face = Some(face);
        }
    }

    fn draw(
        &mut self,
        ctx: &SourceContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        face: &FacePose,
        background: Option<&wgpu::BindGroup>,
        (w, h): (u32, u32),
    ) {
        if self.output.as_ref().is_none_or(|o| o.size != (w, h)) {
            let texture = ctx
                .gpu
                .create_render_texture("avatar", w, h, MODEL_OUTPUT_FORMAT);
            let view = texture.create_view(&Default::default());
            self.output = Some(Output {
                size: (w, h),
                binding: ctx.compositor.create_source_binding(ctx.gpu, &view),
                view,
            });
        }
        let (Some(avatar), Some(output)) = (&mut self.avatar, &self.output) else {
            return;
        };
        avatar.draw(
            ctx.gpu,
            encoder,
            face,
            &self.settings.look(),
            background,
            &output.view,
            Vec2::new(w as f32, h as f32),
        );
        self.dirty = false;
    }

    pub fn frame(&self) -> Option<SourceFrame<'_>> {
        let output = self
            .output
            .as_ref()
            .filter(|_| self.shown != Shown::Nothing)?;
        Some(SourceFrame {
            binding: &output.binding,
            size: Size::new(output.size.0 as f32, output.size.1 as f32),
        })
    }

    /// The source's status, given what the camera itself reports.
    pub fn status(&self, camera: &SourceStatus) -> SourceStatus {
        if *camera != SourceStatus::Active {
            return camera.clone();
        }
        if let Some(e) = &self.load_error {
            return SourceStatus::Error(format!("The avatar couldn't be loaded: {e}"));
        }
        match self.tracking.state() {
            WorkerState::Failed(e) => SourceStatus::Unavailable(format!(
                "Face tracking isn't working, so your camera picture stays hidden ({e})"
            )),
            WorkerState::Loading => SourceStatus::Unavailable("Starting the avatar…".into()),
            WorkerState::Running if self.avatar.is_none() => {
                SourceStatus::Unavailable("Starting the avatar…".into())
            }
            WorkerState::Running => SourceStatus::Active,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use estream_core::SourceId;
    use estream_face::{Face, Landmarks};
    use estream_gpu::{Compositor, GpuOptions, GradientRenderer, readback};
    use std::sync::Mutex;

    const W: u32 = 320;
    const H: u32 = 240;

    #[derive(Default)]
    struct Script {
        state: Option<WorkerState>,
        waiting: Vec<Frame>,
        done: Option<TrackedFrame>,
    }

    /// Tracking that does what the test says, when it says so.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Script>>);

    impl Fake {
        /// Finishes the `skip`-newest waiting picture, with a face at `at` or without one.
        fn finish(&self, skip: usize, at: Option<Vec2>) {
            let mut s = self.0.lock().unwrap();
            let Some(i) = s.waiting.len().checked_sub(skip + 1) else {
                return;
            };
            let frame = s.waiting.remove(i);
            let face = at.map(face);
            s.done = Some(TrackedFrame { frame, face });
        }
    }

    impl Tracking for Fake {
        fn state(&self) -> WorkerState {
            let state = self.0.lock().unwrap().state.clone();
            state.unwrap_or(WorkerState::Running)
        }
        fn buffer(&self) -> Vec<u8> {
            Vec::new()
        }
        fn submit(&self, frame: Frame) {
            self.0.lock().unwrap().waiting.push(frame);
        }
        fn take(&self) -> Option<TrackedFrame> {
            self.0.lock().unwrap().done.take()
        }
        fn recycle(&self, _: Frame) {}
    }

    /// A face 60 pixels high around `at`.
    fn face(at: Vec2) -> Face {
        let points = (0..12).map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            (at + Vec2::from_angle(a) * 30.0).extend(0.0)
        });
        let landmarks = Landmarks {
            points: points.collect(),
            presence: 1.0,
            shapes: Default::default(),
        };
        let mut pose = resting(Vec2::new(W as f32, H as f32));
        pose.head.center = at;
        pose.head.eye_span = 28.0;
        pose.head.radius = 30.0;
        Face { pose, landmarks }
    }

    struct Rig {
        gpu: GpuContext,
        compositor: Arc<Compositor>,
        gradients: GradientRenderer,
        now: Instant,
    }

    impl Rig {
        fn new() -> Self {
            let software = GpuOptions {
                force_software: true,
                ..Default::default()
            };
            let gpu = GpuContext::new_headless(&GpuOptions::default())
                .or_else(|_| GpuContext::new_headless(&software))
                .expect("a GPU adapter (hardware or software)");
            Self {
                compositor: Compositor::new(&gpu),
                gradients: GradientRenderer::new(&gpu),
                gpu,
                now: Instant::now(),
            }
        }

        fn ctx(&self) -> SourceContext<'_> {
            SourceContext {
                gpu: &self.gpu,
                compositor: &self.compositor,
                gradients: &self.gradients,
                source: SourceId::new(),
            }
        }

        fn cover(&self, mode: Mode) -> (Cover, Fake) {
            let fake = Fake::default();
            let settings = CoverSettings::default();
            let cover = Cover::with_tracking(&self.ctx(), &settings, mode, Box::new(fake.clone()));
            (cover, fake)
        }

        /// A cover whose character has loaded.
        fn ready(&self, mode: Mode) -> (Cover, Fake) {
            let (mut cover, fake) = self.cover(mode);
            self.loaded(&mut cover);
            (cover, fake)
        }

        fn loaded(&self, cover: &mut Cover) {
            let end = Instant::now() + Duration::from_secs(20);
            while cover.loading.is_some() {
                assert!(Instant::now() < end, "the character didn't load");
                cover.receive(&self.gpu);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(cover.load_error, None);
        }

        /// A camera picture filled with one brightness, which tells pictures apart.
        fn submit(&self, cover: &mut Cover, luma: u8) {
            let mut data = vec![luma; (W * H) as usize];
            data.resize((W * H * 3 / 2) as usize, 128);
            let picture = Picture {
                data: &data,
                width: W,
                height: H,
                stride: W,
                matrix: YuvMatrix::Bt709,
                full_range: true,
            };
            cover.submit(picture, self.now);
        }

        /// One engine frame, `ms` after the last one.
        fn tick(&mut self, cover: &mut Cover, ms: u64) {
            self.now += Duration::from_millis(ms);
            let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
            cover.tick(&self.ctx(), &mut encoder, self.now);
            self.gpu.queue.submit([encoder.finish()]);
        }

        fn pixels(&self, cover: &Cover) -> Option<Vec<[u8; 4]>> {
            cover.frame()?;
            let texture = cover.output.as_ref()?.view.texture();
            let bytes = readback::read_texture(&self.gpu, texture).unwrap();
            Some(bytes.as_chunks::<4>().0.to_vec())
        }
    }

    fn at(pixels: &[[u8; 4]], p: Vec2) -> [u8; 4] {
        pixels[(p.y as u32 * W + p.x as u32) as usize]
    }

    /// The brightness of the camera picture shown at the edges, if one is.
    fn background(pixels: &[[u8; 4]]) -> Option<u8> {
        let p = pixels[0];
        (p[3] > 0 && p != CARD).then_some(p[1])
    }

    fn assert_card(rig: &Rig, cover: &Cover) {
        let pixels = rig.pixels(cover).expect("the card");
        assert_eq!(pixels[0], CARD);
        assert_ne!(at(&pixels, Vec2::new(160.0, 125.0)), CARD, "no character");
    }

    /// The face area of `face` shows the character, not the camera picture around it.
    fn assert_covered(pixels: &[[u8; 4]], face_at: Vec2, luma: u8) {
        let raw = |p: [u8; 4]| p[..3].iter().all(|c| c.abs_diff(luma) <= 2);
        for p in face(face_at).landmarks.points {
            let p = p.truncate();
            assert!(!raw(at(pixels, p)), "bare at {p} in picture {luma}");
        }
        assert!(!raw(at(pixels, face_at)), "bare face in picture {luma}");
    }

    #[test]
    fn nothing_or_the_card_until_a_face_is_covered() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.cover(Mode::Mask);
        fake.0.lock().unwrap().state = Some(WorkerState::Loading);
        // The character isn't loaded: nothing at all, even with a tracked picture at hand.
        rig.submit(&mut cover, 200);
        fake.finish(0, Some(Vec2::new(160.0, 120.0)));
        assert!(cover.frame().is_none());
        rig.loaded(&mut cover);
        // Pictures come in, the tracker is still loading.
        fake.0.lock().unwrap().done = None;
        for _ in 0..40 {
            rig.submit(&mut cover, 200);
            rig.tick(&mut cover, 33);
            assert_card(&rig, &cover);
        }
        let status = cover.status(&SourceStatus::Active);
        assert!(matches!(status, SourceStatus::Unavailable(_)), "{status:?}");
        // The first face.
        let place = Vec2::new(100.0, 90.0);
        fake.0.lock().unwrap().state = None;
        fake.finish(0, Some(place));
        rig.tick(&mut cover, 33);
        let pixels = rig.pixels(&cover).unwrap();
        assert!(background(&pixels).unwrap().abs_diff(200) <= 2);
        assert_covered(&pixels, place, 200);
        assert_eq!(cover.status(&SourceStatus::Active), SourceStatus::Active);
    }

    #[test]
    fn failed_tracking_keeps_the_card_and_says_so() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Mask);
        fake.0.lock().unwrap().state = Some(WorkerState::Failed("broken".into()));
        for _ in 0..30 {
            rig.submit(&mut cover, 200);
            rig.tick(&mut cover, 33);
            assert_card(&rig, &cover);
        }
        let SourceStatus::Unavailable(why) = cover.status(&SourceStatus::Active) else {
            panic!("the status must say so");
        };
        assert!(why.contains("hidden") && why.contains("broken"), "{why}");
        let camera = SourceStatus::Unavailable("Camera disconnected".into());
        assert_eq!(
            cover.status(&camera),
            camera,
            "the camera's own trouble first"
        );
    }

    #[test]
    fn a_lost_face_holds_the_covered_picture_shortly_then_shows_the_card() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Mask);
        let place = Vec2::new(200.0, 110.0);
        rig.submit(&mut cover, 180);
        fake.finish(0, Some(place));
        rig.tick(&mut cover, 33);
        for ms in (33..1000).step_by(33) {
            // New pictures without a face: brighter, so they would be noticed.
            rig.submit(&mut cover, 240);
            fake.finish(0, None);
            rig.tick(&mut cover, 33);
            if ms < 460 {
                let pixels = rig.pixels(&cover).unwrap();
                assert!(background(&pixels).unwrap().abs_diff(180) <= 2);
                assert_covered(&pixels, place, 180);
            } else if ms > 530 {
                assert_card(&rig, &cover);
            }
        }
    }

    #[test]
    fn the_last_covered_picture_stays_while_the_camera_drops_out() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Mask);
        let place = Vec2::new(150.0, 120.0);
        rig.submit(&mut cover, 180);
        fake.finish(0, Some(place));
        rig.tick(&mut cover, 33);
        for _ in 0..40 {
            rig.tick(&mut cover, 100);
            let pixels = rig.pixels(&cover).unwrap();
            assert!(background(&pixels).unwrap().abs_diff(180) <= 2);
            assert_covered(&pixels, place, 180);
        }
        // It comes back, no face yet.
        rig.submit(&mut cover, 240);
        rig.tick(&mut cover, 33);
        assert_card(&rig, &cover);
    }

    #[test]
    fn avatar_only_never_shows_the_picture_and_follows_the_face() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Avatar);
        let place = Vec2::new(70.0, 80.0);
        for _ in 0..40 {
            rig.submit(&mut cover, 200);
            fake.finish(0, Some(place));
            rig.tick(&mut cover, 33);
            let pixels = rig.pixels(&cover).unwrap();
            for corner in [0, W - 1, (H - 1) * W, W * H - 1] {
                assert_eq!(pixels[corner as usize], [0; 4]);
            }
            assert!(cover.raw.is_none(), "the picture reached the GPU");
        }
        let pixels = rig.pixels(&cover).unwrap();
        assert_eq!(at(&pixels, place)[3], 255, "the character is at the face");
        assert_eq!(at(&pixels, Vec2::new(240.0, 125.0))[3], 0);
        // The face is gone: back to the middle.
        for _ in 0..40 {
            rig.submit(&mut cover, 200);
            fake.finish(0, None);
            rig.tick(&mut cover, 33);
        }
        let pixels = rig.pixels(&cover).unwrap();
        assert_eq!(at(&pixels, Vec2::new(160.0, 125.0))[3], 255);
        assert_eq!(at(&pixels, Vec2::new(40.0, 50.0))[3], 0);
    }

    #[test]
    fn changing_mode_or_character_shows_nothing_uncovered() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Mask);
        let place = Vec2::new(150.0, 120.0);
        rig.submit(&mut cover, 180);
        fake.finish(0, Some(place));
        rig.tick(&mut cover, 33);
        let mut settings = CoverSettings {
            character: "robot".into(),
            avatar_size: 0.1,
            ..Default::default()
        };
        cover.update(&rig.ctx(), &settings, Mode::Mask);
        for _ in 0..3 {
            rig.tick(&mut cover, 16);
            assert_covered(&rig.pixels(&cover).unwrap(), place, 180);
            rig.loaded(&mut cover);
        }
        settings.character = "gone in this version".into();
        cover.update(&rig.ctx(), &settings, Mode::Avatar);
        assert!(cover.frame().is_none(), "a camera picture in Avatar only");
        rig.tick(&mut cover, 16);
        assert_eq!(rig.pixels(&cover).unwrap()[0], [0; 4]);
        cover.update(&rig.ctx(), &settings, Mode::Mask);
        rig.tick(&mut cover, 16);
        assert_card(&rig, &cover);
    }

    /// Anything the camera, the tracker and the user do, in any order: a camera picture is only shown
    /// if a face was found in that very picture, and the face in it is covered.
    #[test]
    fn no_order_of_events_shows_a_bare_face() {
        let mut rig = Rig::new();
        let (mut cover, fake) = rig.ready(Mode::Mask);
        let mut faces: std::collections::HashMap<u8, Vec2> = Default::default();
        let mut seed = 7u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % n
        };
        let (mut luma, mut covered, mut cards) = (0u8, 0, 0);
        for step in 0..1500 {
            match random(10) {
                0..=4 => {
                    // Brightness 100 to 244 in steps of 6 names the picture; its face place
                    // follows from it, so a mix-up shows.
                    luma = (luma + 1) % 25;
                    let place = Vec2::new(
                        60.0 + f32::from(luma * 7 % 25) * 8.0,
                        80.0 + f32::from(luma * 3 % 5) * 20.0,
                    );
                    faces.insert(100 + luma * 6, place);
                    rig.submit(&mut cover, 100 + luma * 6);
                }
                5..=7 => {
                    let skip = random(3) as usize;
                    let place = {
                        let s = fake.0.lock().unwrap();
                        let i = s.waiting.len().checked_sub(skip + 1);
                        i.and_then(|i| faces.get(&s.waiting[i].data[0]).copied())
                    };
                    fake.finish(skip, place.filter(|_| random(4) > 0));
                }
                8 => {
                    let settings = CoverSettings {
                        avatar_size: 0.1 + random(10) as f32 * 0.05,
                        ..Default::default()
                    };
                    let mode = if random(4) == 0 {
                        Mode::Avatar
                    } else {
                        Mode::Mask
                    };
                    cover.update(&rig.ctx(), &settings, mode);
                }
                _ => {}
            }
            let ms = [5, 16, 33, 300][random(4) as usize];
            rig.tick(&mut cover, ms);
            let Some(pixels) = rig.pixels(&cover) else {
                continue;
            };
            let Some(shown) = background(&pixels) else {
                cards += 1;
                continue;
            };
            assert_eq!(cover.mode, Mode::Mask, "step {step}");
            let near = |l: &&u8| l.abs_diff(shown) <= 2;
            let luma = *faces.keys().find(near).expect("a known picture");
            assert_covered(&pixels, faces[&luma], luma);
            covered += 1;
        }
        assert!(
            covered > 200 && cards > 200,
            "{covered} covered, {cards} not"
        );
    }

    /// The whole chain with the real tracker on a real picture.
    #[test]
    fn a_real_face_is_found_and_masked() {
        let mut rig = Rig::new();
        let jpg = include_bytes!("../../estream-face/tests/data/face.jpg");
        let gray = image::load_from_memory(jpg).unwrap().to_luma8();
        let (w, h) = (gray.width() & !1, gray.height() & !1);
        let mut data: Vec<u8> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| gray.get_pixel(x, y).0[0])
            .collect();
        data.resize((w * h * 3 / 2) as usize, 128);
        let picture = Picture {
            data: &data,
            width: w,
            height: h,
            stride: w,
            matrix: YuvMatrix::Bt709,
            full_range: true,
        };
        let settings = CoverSettings::default();
        let mut cover = Cover::new(&rig.ctx(), &settings, Mode::Mask);
        let end = Instant::now() + Duration::from_secs(30);
        while cover.shown != Shown::Covered {
            assert!(
                Instant::now() < end,
                "{:?}",
                cover.status(&SourceStatus::Active)
            );
            cover.submit(picture, rig.now);
            rig.tick(&mut cover, 33);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(cover.status(&SourceStatus::Active), SourceStatus::Active);
        let pixels = rig.pixels(&cover).unwrap();
        if let Some(path) = std::env::var_os("CLUTCH_SAVE_PICTURE") {
            readback::save_png(std::path::Path::new(&path), w, h, pixels.as_flattened()).unwrap();
        }
        // The face is at (184, 245) and about 150 pixels high; the corner is untouched.
        let raw = |x: u32, y: u32| gray.get_pixel(x, y).0[0];
        let shown = |x: u32, y: u32| pixels[(y * w + x) as usize];
        assert!(shown(3, 3)[1].abs_diff(raw(3, 3)) <= 3);
        let spots = (150..=220)
            .step_by(5)
            .flat_map(|x| (185..=305).step_by(5).map(move |y| (x, y)));
        let bare = spots.filter(|(x, y)| {
            let p = shown(*x, *y);
            p[..3].iter().all(|c| c.abs_diff(raw(*x, *y)) <= 2)
        });
        assert!(bare.count() < 10, "the face shows");
    }

    #[test]
    fn settings_from_other_versions() {
        let parse = |v: serde_json::Value| serde_json::from_value::<CoverSettings>(v);
        let old = parse(serde_json::json!({ "device": "x" })).unwrap();
        assert_eq!(old.mode(), None, "cameras from before stay as they were");
        let newer = parse(serde_json::json!({ "avatar": "hologram" })).unwrap();
        assert_eq!(
            newer.mode(),
            Some(Mode::Avatar),
            "unknown choices hide the face"
        );
        assert!(parse(serde_json::json!({ "avatar": 3 })).is_err());
        // Someone else's own character: a built-in one is shown, and the list says why.
        let theirs =
            parse(serde_json::json!({ "avatar": "mask", "character": "my-12ab" })).unwrap();
        assert_eq!(theirs.chosen(), Chosen::BuiltIn(DEFAULT_CHARACTER));
        let list = theirs.properties(false);
        let choice = list.iter().find(|p| p.key == "character").unwrap();
        choice.check(&serde_json::json!("my-12ab")).unwrap();
        for all in CoverSettings::default().properties(true) {
            if all.key == LIBRARY_BUTTON {
                continue;
            }
            let value = serde_json::to_value(CoverSettings::default()).unwrap();
            all.check(&value[&all.key]).unwrap();
        }
    }
}
