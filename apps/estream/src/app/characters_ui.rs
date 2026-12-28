//! "My characters": the user's own avatars. Putting one together from parts, importing a VRM or GLB
//! file, and changing or deleting them, with a preview that moves by itself. The preview never
//! opens a camera.

use super::*;
use crate::ui::{CharacterRow, CharacterSlot, CharactersView};
use estream_avatar::{
    Avatar, Character, CharacterData, Content, Details, Expression, FacePose, HeadPose, Library,
    Look, Own, Pick, Placement, Recipe, Slot, import,
};
use estream_gpu::{Compositor, MODEL_OUTPUT_FORMAT, ModelRenderer, readback};
use glam::{EulerRot, Quat, Vec2};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

/// Pixels of the preview.
const SIZE: u32 = 440;
const FRAME: Duration = Duration::from_millis(40);

fn slot_key(slot: Slot) -> &'static str {
    match slot {
        Slot::Head => "head",
        Slot::Eyes => "eyes",
        Slot::Mouth => "mouth",
        Slot::Hat => "hat",
        Slot::Extra => "extra",
    }
}

fn slot_of(key: &str) -> Option<Slot> {
    Slot::ALL.into_iter().find(|s| slot_key(*s) == key)
}

/// What the preview should show.
enum Wanted {
    Recipe(Recipe),
    Own(Own),
    File(PathBuf),
    Model(Arc<Vec<u8>>, Placement),
}

/// What became of the last file.
type Opened = Result<(Arc<Vec<u8>>, Details), String>;

#[derive(Default)]
struct Shared {
    wanted: Mutex<Option<Wanted>>,
    picture: Mutex<Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>>,
    opened: Mutex<Option<Opened>>,
    failed: Mutex<Option<String>>,
    stop: AtomicBool,
}

fn put<T>(to: &Mutex<Option<T>>, value: T) {
    *to.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
}

fn take<T>(from: &Mutex<Option<T>>) -> Option<T> {
    from.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Draws the preview on its own thread while the window is open.
struct Preview(Arc<Shared>);

impl Drop for Preview {
    fn drop(&mut self) {
        self.0
            .stop
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

fn open_file(path: &Path) -> Result<(CharacterData, Arc<Vec<u8>>, Details), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 200 << 20 {
        return Err("the file is larger than 200 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let (data, details) = import(&bytes, &Placement::default()).map_err(|e| e.to_string())?;
    Ok((data, Arc::new(bytes), details))
}

impl Shared {
    fn load(&self, wanted: Wanted) -> Option<CharacterData> {
        let loaded = match wanted {
            Wanted::Recipe(recipe) => recipe.build().map_err(|e| e.to_string()),
            Wanted::Own(own) => Library::open()
                .ok_or_else(|| "it wasn't found".to_owned())
                .and_then(|l| l.load(&own)),
            Wanted::Model(bytes, placement) => import(&bytes, &placement)
                .map(|(data, _)| data)
                .map_err(|e| e.to_string()),
            Wanted::File(path) => {
                return match open_file(&path) {
                    Ok((data, bytes, details)) => {
                        put(&self.opened, Ok((bytes, details)));
                        Some(data)
                    }
                    Err(e) => {
                        put(&self.opened, Err(e));
                        None
                    }
                };
            }
        };
        loaded.map_err(|e| put(&self.failed, e)).ok()
    }

    fn run(&self, gpu: &GpuContext) {
        let compositor = Compositor::new(gpu);
        let renderer = ModelRenderer::new(gpu, &compositor.source_bindings());
        let texture =
            gpu.create_render_texture("character preview", SIZE, SIZE, MODEL_OUTPUT_FORMAT);
        let mut avatar: Option<Avatar> = None;
        let started = Instant::now();
        while !self.stop.load(std::sync::atomic::Ordering::Acquire) {
            let frame = Instant::now();
            if let Some(data) = take(&self.wanted).and_then(|w| self.load(w)) {
                let character = Arc::new(Character::new(gpu, &renderer, data));
                match &mut avatar {
                    Some(avatar) => avatar.set_character(character),
                    None => avatar = Some(Avatar::new(gpu, renderer.clone(), character)),
                }
            }
            if let Some(avatar) = &mut avatar {
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                avatar.draw(
                    gpu,
                    &mut encoder,
                    &acting(started.elapsed().as_secs_f32()),
                    &Look::default(),
                    None,
                    &texture.create_view(&Default::default()),
                    Vec2::splat(SIZE as f32),
                );
                gpu.queue.submit([encoder.finish()]);
                if let Ok(pixels) = readback::read_texture(gpu, &texture) {
                    let buffer = slint::SharedPixelBuffer::clone_from_slice(&pixels, SIZE, SIZE);
                    put(&self.picture, buffer);
                }
            }
            std::thread::sleep(FRAME.saturating_sub(frame.elapsed()));
        }
    }
}

/// A face that looks around, blinks, talks and smiles, `t` seconds in.
fn acting(t: f32) -> FacePose {
    let wave = |speed: f32, shift: f32| (t * speed + shift).sin();
    // Now and then, for a moment.
    let blink = (1.0 - ((t % 3.1) - 2.9).abs() / 0.1).max(0.0);
    let talks = (t % 9.0) > 5.0 && (t % 9.0) < 8.0;
    let mouth = if talks {
        (wave(11.0, 0.0) * 0.5 + wave(7.3, 1.0) * 0.4)
            .abs()
            .min(1.0)
    } else {
        0.0
    };
    let smile = ((t * 0.7).sin() * 1.6).clamp(0.0, 1.0);
    let brow = (wave(0.9, 2.0) * 2.0 - 1.0).clamp(0.0, 1.0);
    FacePose {
        head: HeadPose {
            center: Vec2::new(0.5, 0.54) * SIZE as f32,
            eye_span: SIZE as f32 * 0.17,
            radius: 1.0,
            rotation: Quat::from_euler(
                EulerRot::YXZ,
                wave(0.8, 0.0) * 0.45,
                wave(0.55, 1.0) * 0.12,
                wave(0.45, 2.0) * 0.08,
            ),
        },
        eye_left: 1.0 - blink,
        eye_right: 1.0 - blink,
        mouth,
        expression: Expression {
            smile,
            pucker: 0.0,
            brow_left: brow,
            brow_right: brow,
            look: Vec2::new(wave(0.8, 0.6) * 0.5, wave(0.6, 0.0) * 0.2),
        },
    }
}

#[derive(Default)]
enum Page {
    #[default]
    List,
    Create(Recipe),
    Import {
        bytes: Option<Arc<Vec<u8>>>,
        details: Details,
        placement: Placement,
    },
}

/// The open window.
pub(super) struct Characters {
    preview: Preview,
    page: Page,
    /// The character being changed, or none for a new one.
    editing: Option<Own>,
    name: String,
    /// Chosen in the list.
    current: String,
    /// "Delete" was pressed once for this one.
    deleting: String,
    reading: bool,
    message: String,
}

impl App {
    pub fn characters_open(&mut self) {
        let shared = Arc::new(Shared::default());
        let (gpu, worker) = (self.gpu.clone(), shared.clone());
        let spawned = std::thread::Builder::new()
            .name("character-preview".into())
            .spawn(move || worker.run(&gpu));
        if let Err(e) = spawned {
            self.toast(format!("The window couldn't open: {e}"), true);
            return;
        }
        let own = estream_avatar::own_characters();
        let used = self.current_setting("character");
        let used = used.as_ref().and_then(|v| v.as_str()).unwrap_or_default();
        let current = own.iter().find(|o| o.id == used).or(own.first());
        let current = current.cloned();
        self.characters = Some(Characters {
            preview: Preview(shared),
            page: Page::List,
            editing: None,
            name: String::new(),
            current: current.as_ref().map(|o| o.id.clone()).unwrap_or_default(),
            deleting: String::new(),
            reading: false,
            message: String::new(),
        });
        // With nothing to list yet, start with something to look at.
        match current {
            Some(own) => self.characters_show(Wanted::Own(own)),
            None => self.characters_show(Wanted::Recipe(Recipe::default())),
        }
        if let Some(w) = self.window() {
            w.set_characters_image(Default::default());
            w.set_characters_open(true);
        }
        self.characters_refresh();
    }

    pub fn characters_close(&mut self) {
        self.picker_close();
        self.characters = None;
        if let Some(w) = self.window() {
            w.set_characters_open(false);
            w.set_characters_image(Default::default());
        }
    }

    fn characters_show(&mut self, wanted: Wanted) {
        if let Some(c) = &self.characters {
            put(&c.preview.0.wanted, wanted);
        }
    }

    /// New pictures and finished files from the preview's thread.
    pub(super) fn tick_characters(&mut self) {
        let Some(c) = &mut self.characters else {
            return;
        };
        let picture = take(&c.preview.0.picture);
        let mut changed = false;
        if let Some(opened) = take(&c.preview.0.opened) {
            changed = true;
            c.reading = false;
            match opened {
                Ok((bytes, details)) => {
                    if !details.name.is_empty() {
                        c.name.clone_from(&details.name);
                    }
                    c.page = Page::Import {
                        bytes: Some(bytes),
                        details,
                        placement: Placement::default(),
                    };
                }
                Err(e) => c.message = format!("This file can't be used: {e}"),
            }
        }
        if let Some(e) = take(&c.preview.0.failed) {
            changed = true;
            c.message = format!("This character couldn't be loaded: {e}");
        }
        if let (Some(picture), Some(w)) = (picture, self.window()) {
            w.set_characters_image(slint::Image::from_rgba8(picture));
        }
        if changed {
            self.characters_refresh();
        }
    }

    fn characters_refresh(&mut self) {
        let (Some(c), Some(w)) = (&self.characters, self.window()) else {
            return;
        };
        let own = estream_avatar::own_characters();
        let rows = own.iter().map(|o| CharacterRow {
            id: o.id.as_str().into(),
            name: o.name.as_str().into(),
            kind: match &o.content {
                Content::Recipe(_) => "Made here".into(),
                Content::Model { author, .. } if author.is_empty() => "Imported".into(),
                Content::Model { author, .. } => format!("Imported, by {author}").into(),
            },
            current: o.id == c.current,
            deleting: o.id == c.deleting,
        });
        let mut view = CharactersView {
            page: "list".into(),
            rows: ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())),
            name: c.name.as_str().into(),
            message: c.message.as_str().into(),
            reading: c.reading,
            changing: c.editing.is_some(),
            ..Default::default()
        };
        match &c.page {
            Page::List => {}
            Page::Create(recipe) => {
                view.page = "create".into();
                let slots = Slot::ALL.map(|slot| slot_view(recipe, slot));
                view.slots = ModelRc::new(VecModel::from(slots.to_vec()));
            }
            Page::Import {
                details, placement, ..
            } => {
                view.page = "import".into();
                view.author = details.author.as_str().into();
                let license = details
                    .license
                    .iter()
                    .map(|l| SharedString::from(l.as_str()));
                view.license = ModelRc::new(VecModel::from(license.collect::<Vec<_>>()));
                view.face = match (details.blinks, details.talks) {
                    (true, true) => "",
                    (true, false) => "It blinks with you, but its mouth won't move.",
                    (false, true) => "Its mouth moves with yours, but it won't blink.",
                    (false, false) => {
                        "Its face won't move: the model has no face shapes. It still follows your \
                         head."
                    }
                }
                .into();
                view.turn = (placement.turn / 90.0).round() as i32;
                view.size = placement.size;
                view.up = placement.up;
            }
        }
        w.set_characters(view);
    }

    /// A button in the window. `index` is the row or option it belongs to.
    pub fn characters_act(&mut self, what: &str, id: &str, index: i32) {
        let Some(c) = &mut self.characters else {
            return;
        };
        c.message.clear();
        if what != "delete" {
            c.deleting.clear();
        }
        let row = || {
            let own = estream_avatar::own_characters();
            own.iter().find(|o| o.id == id).cloned()
        };
        match what {
            "select" => {
                if let Some(own) = row() {
                    c.current.clone_from(&own.id);
                    self.characters_show(Wanted::Own(own));
                }
            }
            "use" => {
                if row().is_some() {
                    self.set_setting("character", id.into());
                    self.characters_close();
                    return;
                }
            }
            "edit" => {
                if let Some(own) = row() {
                    c.current.clone_from(&own.id);
                    c.name.clone_from(&own.name);
                    c.page = match &own.content {
                        Content::Recipe(recipe) => Page::Create(recipe.clone()),
                        Content::Model {
                            turn,
                            size,
                            up,
                            author,
                            license,
                            ..
                        } => Page::Import {
                            bytes: None,
                            details: Details {
                                name: own.name.clone(),
                                author: author.clone(),
                                license: license.clone(),
                                blinks: true,
                                talks: true,
                                placed: false,
                            },
                            placement: Placement {
                                turn: *turn,
                                size: *size,
                                up: *up,
                            },
                        },
                    };
                    c.editing = Some(own.clone());
                    self.characters_show(Wanted::Own(own));
                }
            }
            "delete" if c.deleting != id => c.deleting = id.into(),
            "delete" => {
                c.deleting.clear();
                let done = Library::open().map(|l| l.delete(id));
                if let Some(Err(e)) = done {
                    c.message = format!("It couldn't be deleted: {e}");
                }
                // The camera's list of characters is different now.
                self.props_generation += 1;
                self.refresh();
            }
            "create" => {
                let recipe = Recipe::default();
                c.page = Page::Create(recipe.clone());
                c.editing = None;
                c.name = "My character".into();
                self.characters_show(Wanted::Recipe(recipe));
            }
            "import" => {
                let picked = crate::file_dialog::new()
                    .set_title("Import a character")
                    .add_filter("VRM or GLB models", &["vrm", "glb"])
                    .pick_file();
                if let Some(path) = picked {
                    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
                    c.name = name.unwrap_or_default();
                    c.editing = None;
                    c.reading = true;
                    self.characters_show(Wanted::File(path));
                }
            }
            "part" => {
                if let (Page::Create(recipe), Some(slot)) = (&mut c.page, slot_of(id)) {
                    let none = i32::from(slot.optional());
                    let part = usize::try_from(index - none).ok();
                    let part = part.and_then(|i| slot.choices().nth(i));
                    // Each part starts in its own color.
                    *recipe.pick_mut(slot) = Pick {
                        part: part.map(|p| p.id.to_owned()).unwrap_or_default(),
                        color: None,
                    };
                    let wanted = Wanted::Recipe(recipe.clone());
                    self.characters_show(wanted);
                }
            }
            "surprise" => {
                if let Page::Create(recipe) = &mut c.page {
                    *recipe = surprise(uuid::Uuid::now_v7().as_u128());
                    let wanted = Wanted::Recipe(recipe.clone());
                    self.characters_show(wanted);
                }
            }
            "turn" => self.characters_place(|p| p.turn = index as f32 * 90.0),
            "back" => {
                c.page = Page::List;
                c.editing = None;
                let own = estream_avatar::own_characters();
                let current = own.iter().find(|o| o.id == c.current).cloned();
                if let Some(own) = current {
                    self.characters_show(Wanted::Own(own));
                }
            }
            "save" => {
                self.characters_save();
                return;
            }
            _ => {}
        }
        self.characters_refresh();
    }

    pub fn characters_name(&mut self, name: &str) {
        if let Some(c) = &mut self.characters {
            c.name = name.into();
        }
    }

    pub fn characters_number(&mut self, key: &str, value: f32) {
        self.characters_place(|p| match key {
            "size" => p.size = value,
            _ => p.up = value,
        });
        self.characters_refresh();
    }

    fn characters_place(&mut self, change: impl FnOnce(&mut Placement)) {
        let Some(c) = &mut self.characters else {
            return;
        };
        let Page::Import {
            bytes, placement, ..
        } = &mut c.page
        else {
            return;
        };
        change(placement);
        let placement = *placement;
        let wanted = match (bytes, &c.editing) {
            (Some(bytes), _) => Wanted::Model(bytes.clone(), placement),
            (None, Some(own)) => Wanted::Own(placed(own, &placement)),
            (None, None) => return,
        };
        self.characters_show(wanted);
    }

    /// The color picker changed a part's color.
    pub(super) fn characters_color(&mut self, slot: &str, color: slint::Color) {
        let Some(c) = &mut self.characters else {
            return;
        };
        if let (Page::Create(recipe), Some(slot)) = (&mut c.page, slot_of(slot)) {
            recipe.pick_mut(slot).color = Some([color.red(), color.green(), color.blue()]);
            let wanted = Wanted::Recipe(recipe.clone());
            self.characters_show(wanted);
            self.characters_refresh();
        }
    }

    fn characters_save(&mut self) {
        let Some(c) = &mut self.characters else {
            return;
        };
        let Some(library) = Library::open() else {
            return;
        };
        let saved = match (&c.page, &c.editing) {
            (Page::List, _) => return,
            (Page::Create(recipe), None) => library.add_recipe(&c.name, recipe),
            (Page::Create(recipe), Some(own)) => {
                let own = Own {
                    name: c.name.clone(),
                    content: Content::Recipe(recipe.clone()),
                    ..own.clone()
                };
                library.save(&own).map(|()| own)
            }
            (Page::Import { placement, .. }, Some(own)) => {
                let own = Own {
                    name: c.name.clone(),
                    ..placed(own, placement)
                };
                library.save(&own).map(|()| own)
            }
            (
                Page::Import {
                    bytes: Some(bytes),
                    details,
                    placement,
                },
                None,
            ) => library.add_model(bytes, &c.name, placement, details),
            (Page::Import { bytes: None, .. }, None) => return,
        };
        match saved {
            Ok(own) => {
                let new = c.editing.is_none();
                c.editing = None;
                c.page = Page::List;
                c.current.clone_from(&own.id);
                self.picker_close();
                // What was just made is what the user wants to see.
                if new {
                    self.set_setting("character", own.id.as_str().into());
                }
                self.props_generation += 1;
                self.refresh();
            }
            Err(e) => c.message = format!("It couldn't be saved: {e}"),
        }
        self.characters_refresh();
    }
}

/// `own` with its model put in place differently.
fn placed(own: &Own, placement: &Placement) -> Own {
    let mut own = own.clone();
    if let Content::Model { turn, size, up, .. } = &mut own.content {
        (*turn, *size, *up) = (placement.turn, placement.size, placement.up);
    }
    own
}

fn slot_view(recipe: &Recipe, slot: Slot) -> CharacterSlot {
    let choice = recipe.choice(slot);
    let mut options: Vec<SharedString> = Vec::new();
    if slot.optional() {
        options.push("None".into());
    }
    let first = options.len();
    options.extend(slot.choices().map(|c| SharedString::from(c.name)));
    let at = choice.and_then(|now| slot.choices().position(|c| c.id == now.id));
    // "None" has no color, even if one was picked before.
    let color = choice.and_then(|c| recipe.pick(slot).color.or_else(|| c.color()));
    CharacterSlot {
        key: slot_key(slot).into(),
        label: match slot {
            Slot::Head => "Head",
            Slot::Eyes => "Eyes",
            Slot::Mouth => "Mouth",
            Slot::Hat => "Hat",
            Slot::Extra => "Extra",
        }
        .into(),
        options: ModelRc::new(VecModel::from(options)),
        current: at.map_or(0, |i| i + first) as i32,
        has_color: color.is_some(),
        color: color
            .map(|[r, g, b]| slint::Color::from_rgb_u8(r, g, b))
            .unwrap_or_default(),
    }
}

/// Random parts and colors.
fn surprise(mut random: u128) -> Recipe {
    let mut next = |below: usize| {
        let n = (random % below as u128) as usize;
        random /= below as u128;
        n
    };
    const COLORS: [[u8; 3]; 10] = [
        [240, 185, 140],
        [146, 96, 62],
        [90, 58, 40],
        [120, 200, 90],
        [90, 170, 240],
        [230, 60, 80],
        [250, 200, 60],
        [160, 100, 240],
        [240, 130, 190],
        [230, 232, 240],
    ];
    let mut recipe = Recipe::default();
    for slot in Slot::ALL {
        let count = slot.choices().count();
        let skip = slot == Slot::Extra && next(3) == 0;
        let part = slot.choices().nth(next(count)).filter(|_| !skip);
        *recipe.pick_mut(slot) = Pick {
            part: part.map(|p| p.id.to_owned()).unwrap_or_default(),
            color: (slot != Slot::Mouth && next(2) == 0).then(|| COLORS[next(COLORS.len())]),
        };
    }
    recipe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surprises_always_make_a_character() {
        for i in 0..200u128 {
            let recipe = surprise(i.wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835));
            for slot in Slot::ALL {
                let view = slot_view(&recipe, slot);
                assert!(slot.optional() || recipe.choice(slot).is_some());
                assert!((view.current as usize) < view.options.iter().count());
                assert_eq!(
                    view.has_color,
                    slot != Slot::Mouth && recipe.choice(slot).is_some()
                );
            }
        }
    }

    #[test]
    fn the_preview_blinks_talks_and_smiles() {
        let poses: Vec<_> = (0..400).map(|i| acting(i as f32 * 0.04)).collect();
        assert!(poses.iter().any(|p| p.eye_left < 0.5) && poses.iter().any(|p| p.eye_left == 1.0));
        assert!(poses.iter().any(|p| p.mouth > 0.6) && poses.iter().any(|p| p.mouth == 0.0));
        assert!(poses.iter().any(|p| p.expression.smile == 1.0));
        assert!(poses.iter().all(|p| (0.0..=1.0).contains(&p.eye_left)));
    }
}
