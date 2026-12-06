//! The soundboard in the app: playing pads (clicks, hotkeys, macros, remote control), the
//! Soundboard mixer source and the effects layers the pads need, and the panel and editor.
//! Every change to the board is a `SetSoundboard` command (undoable, saved with the setup).

use super::*;
use crate::overlay::soundboard as effects;
use crate::soundboard::{Press, VisualFile, file_name};
use crate::ui::{BoardForm, PadCanvas, PadForm, PadRow};
use estream_core::PadId;
use estream_project::soundboard::{COLORS, SOUND_FILES, VISUAL_FILES, archive, shared};
use estream_project::{
    Again, Chord, Hear, Pad, PadAnimation, PadPage, PadSound, PadVisual, Place, Soundboard,
};
use std::sync::mpsc::{Receiver, Sender, channel};

/// The soundboard's state in the UI.
#[derive(Default)]
pub(super) struct BoardUi {
    /// The page shown on the panel and in the editor.
    page: usize,
    editing: bool,
    /// The pad open in the editor.
    pad: Option<PadId>,
    recording: Option<Recording>,
    /// A line under the editor's title (what an import or share did).
    note: String,
    /// Pad pictures by file (`None`: not a picture Clutch can show).
    pictures: HashMap<String, Option<slint::Image>>,
    /// Editor previews of pad visuals by file (a video's first frame), `None` while one is
    /// being made or when there is none.
    previews: HashMap<String, Option<slint::Image>>,
    /// Video frames made in the background: (file, the JPEG made).
    frames: Option<(Sender<Frame>, Receiver<Frame>)>,
    /// The project the board was last shown from.
    seen: Option<Arc<Project>>,
    /// Effects for layers whose page hasn't connected yet (a layer just added): (layer,
    /// message, since).
    pending: Vec<(String, String, Instant)>,
    /// The shared reactions as last read or written (written again only when they change).
    shared: Option<Soundboard>,
}

/// A preview frame made in the background: the visual's file and the JPEG made, if any.
type Frame = (String, Option<PathBuf>);

/// Which hotkey is being recorded.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Recording {
    Pad,
    StopAll,
}

const ANIMATIONS: [PadAnimation; 4] = [
    PadAnimation::None,
    PadAnimation::Fade,
    PadAnimation::Pop,
    PadAnimation::Slide,
];
const HEAR: [Hear; 3] = [Hear::Both, Hear::Stream, Hear::Me];
const AGAIN: [Again; 3] = [Again::Restart, Again::Stop, Again::Layer];
/// An effect waits this long for its layer's page to load.
const PAGE_WAIT: Duration = Duration::from_secs(10);
/// Pictures a pad tile can show (others show the pad's icon).
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif"];

fn color(c: Rgba8) -> slint::Color {
    slint::Color::from_argb_u8(c.a, c.r, c.g, c.b)
}

/// A frame half a second into `file` (or its last, if shorter) as a JPEG in the temp folder.
fn preview_frame(file: &str) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut h);
    let dir = std::env::temp_dir().join("clutch-pad-previews");
    std::fs::create_dir_all(&dir).ok()?;
    let out = dir.join(format!("{:016x}.jpg", h.finish()));
    estream_media::thumbnail::thumbnail(std::path::Path::new(file), 0.5, 480, &out).ok()?;
    Some(out)
}

fn ext(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

impl App {
    fn soundboard(&self) -> Soundboard {
        self.engine
            .as_ref()
            .map(|e| e.snapshot().soundboard.clone())
            .unwrap_or_default()
    }

    /// Changes the soundboard (one undo step), then adds what it now needs.
    fn change_board(&mut self, f: impl FnOnce(&mut Soundboard, usize)) {
        let Some(engine) = &self.engine else {
            return;
        };
        let before = engine.snapshot().soundboard.clone();
        let mut board = before.clone();
        f(&mut board, self.board_ui.page);
        if board != before && self.exec(Command::SetSoundboard { soundboard: board }) {
            self.ensure_board_outputs();
        }
        self.refresh_board();
    }

    /// Adds what the board needs and isn't there: the Soundboard mixer source when a pad plays
    /// to the stream, and an effects layer on top of every scene of each canvas a pad's visual
    /// shows on (moved back to the top when something was added above it).
    pub(super) fn ensure_board_outputs(&mut self) {
        let Some(engine) = &self.engine else {
            return;
        };
        let p = engine.snapshot();
        let board = &p.soundboard;
        let mut commands = Vec::new();
        if board.reaches_stream()
            && !p
                .sources
                .iter()
                .any(|s| s.kind == estream_media::soundboard::KIND)
        {
            let mut def = SourceDef::new(
                "Reactions",
                estream_media::soundboard::KIND,
                serde_json::json!({}),
            );
            def.audio.global = true;
            // Pads the streamer hears play on the monitoring device themselves.
            def.audio.monitoring = Monitoring::Off;
            commands.push(Command::AddSource {
                source: def,
                index: usize::MAX,
            });
        }
        for canvas in &p.canvases {
            let wanted = board
                .pads()
                .filter_map(|pad| pad.visual.as_ref())
                .any(|v| v.shows_on(canvas.id));
            if !wanted {
                continue;
            }
            let settings = effects::settings(canvas.id, canvas.width, canvas.height);
            let existing = p.sources.iter().find(|s| {
                s.kind == effects::KIND
                    && effects::canvas_of(&s.settings) == Some(canvas.id.to_string())
            });
            let layer = match existing {
                Some(s) => {
                    let size =
                        |v: &serde_json::Value| (v.get("width").cloned(), v.get("height").cloned());
                    if size(&s.settings) != size(&settings) {
                        commands.push(Command::SetSourceSettings {
                            source: s.id,
                            settings,
                        });
                    }
                    s.id
                }
                None => {
                    let name = if p.canvases.len() > 1 {
                        format!("Reactions on screen ({})", canvas.name)
                    } else {
                        "Reactions on screen".to_owned()
                    };
                    let def = SourceDef::new(name, effects::KIND, settings);
                    let id = def.id;
                    commands.push(Command::AddSource {
                        source: def,
                        index: usize::MAX,
                    });
                    id
                }
            };
            for scene in p.scenes.iter().filter(|s| s.canvas == canvas.id) {
                match scene
                    .items
                    .iter()
                    .position(|i| i.source_id() == Some(layer))
                {
                    None => {
                        let mut item = SceneItem::source(layer);
                        item.locked = true;
                        commands.push(Command::AddItem {
                            scene: scene.id,
                            parent: None,
                            index: usize::MAX,
                            item,
                        });
                    }
                    Some(i) if i + 1 < scene.items.len() => commands.push(Command::MoveItem {
                        scene: scene.id,
                        item: scene.items[i].id,
                        parent: None,
                        index: usize::MAX,
                    }),
                    Some(_) => {}
                }
            }
        }
        if !commands.is_empty() {
            self.exec(Command::Batch { commands });
        }
    }

    /// Plays pad `id` as if it had been clicked (pressed again: as the pad says).
    pub(super) fn play_pad_now(&mut self, id: PadId) -> Result<(), String> {
        let pad = self
            .soundboard()
            .find(id)
            .cloned()
            .ok_or("that pad no longer exists")?;
        if pad.sound.is_none() && pad.visual.is_none() {
            return Err(format!(
                "“{}” has no sound or picture yet: edit reactions to add one",
                pad.name
            ));
        }
        match self.board.press(&pad) {
            Press::Stop => {
                self.stop_pad(id);
                self.refresh_board();
                return Ok(());
            }
            Press::Play { restart: true } => self.stop_pad(id),
            Press::Play { restart: false } => {}
        }
        self.ensure_board_outputs();
        let now = Instant::now();
        let device = self.monitor_device();
        let seconds = match self.board.start_sound(&pad, &device, now) {
            Ok(s) => s,
            Err(e) if pad.visual.is_some() => {
                self.toast(e, true);
                0.0
            }
            Err(e) => return Err(e),
        };
        if let Some(v) = &pad.visual {
            self.show_effect(&pad, v);
        }
        self.board.mark(&pad, seconds, now);
        self.refresh_board();
        Ok(())
    }

    /// The effects layers: (their canvas, their source id).
    fn effect_layers(&self) -> Vec<(Option<CanvasId>, String)> {
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let p = engine.snapshot();
        p.sources
            .iter()
            .filter(|s| s.kind == effects::KIND)
            .map(|s| {
                let canvas = effects::canvas_of(&s.settings).and_then(|c| {
                    p.canvases
                        .iter()
                        .find(|x| x.id.to_string() == c)
                        .map(|x| x.id)
                });
                (canvas, s.id.to_string())
            })
            .collect()
    }

    fn show_effect(&mut self, pad: &Pad, visual: &PadVisual) {
        let file = match self.board.visual_file(&visual.file) {
            VisualFile::Ready(f) => f,
            VisualFile::Preparing => {
                self.toast(
                    format!(
                        "“{}”: its video is still being prepared, try again in a moment",
                        pad.name
                    ),
                    false,
                );
                return;
            }
            VisualFile::Failed => {
                self.toast(
                    format!("“{}”: its video can't be shown (see the log)", pad.name),
                    true,
                );
                return;
            }
        };
        let Some(server) = &self.overlay else {
            return;
        };
        let message = effects::effect_message(pad, visual, &file, server);
        for (canvas, source) in self.effect_layers() {
            if !canvas.is_some_and(|c| visual.shows_on(c)) {
                continue;
            }
            if server.has_page(&source) {
                server.send(Some(&source), &message);
            } else {
                self.board_ui
                    .pending
                    .push((source, message.clone(), Instant::now()));
            }
        }
    }

    fn stop_pad(&mut self, id: PadId) {
        self.board.stop(id);
        let key = id.to_string();
        self.board_ui.pending.retain(|(_, m, _)| !m.contains(&key));
        if let Some(server) = &self.overlay {
            let message = effects::stop_message(Some(id));
            for (_, source) in self.effect_layers() {
                server.send(Some(&source), &message);
            }
        }
    }

    /// Stops every pad's sound and visual at once.
    pub(super) fn stop_all_pads(&mut self) {
        self.board.stop_all();
        self.board_ui.pending.clear();
        if let Some(server) = &self.overlay {
            let message = effects::stop_message(None);
            for (_, source) in self.effect_layers() {
                server.send(Some(&source), &message);
            }
        }
        self.refresh_board();
    }

    pub(super) fn board_pad_names(&self) -> Vec<String> {
        self.soundboard().pads().map(|p| p.name.clone()).collect()
    }

    /// Plays the pad with this name (or id).
    pub(super) fn play_pad_named(&mut self, name: &str) -> Result<(), String> {
        let id = self
            .soundboard()
            .by_name(name)
            .map(|p| p.id)
            .ok_or_else(|| format!("no reaction named “{name}”"))?;
        self.play_pad_now(id)
    }

    /// Decoded sounds, finished pads, and edits made elsewhere (undo, setup switch).
    pub(super) fn tick_soundboard(&mut self) {
        let ended = self.board.poll(Instant::now());
        if !self.board_ui.pending.is_empty()
            && let Some(server) = &self.overlay
        {
            self.board_ui.pending.retain(|(source, message, since)| {
                if server.has_page(source) {
                    server.send(Some(source), message);
                    return false;
                }
                since.elapsed() < PAGE_WAIT
            });
        }
        let Some(snapshot) = self.engine.as_ref().map(|e| e.snapshot()) else {
            return;
        };
        let changed = match &self.board_ui.seen {
            Some(seen) => !Arc::ptr_eq(seen, &snapshot) && seen.soundboard != snapshot.soundboard,
            None => true,
        };
        self.board_ui.seen = Some(snapshot.clone());
        if changed {
            self.write_shared_reactions(&snapshot.soundboard);
            self.board.preload(&snapshot.soundboard);
            let cache = self.paths.soundboard_videos();
            self.board.prepare_videos(&snapshot.soundboard, &cache);
        }
        let previews = self.take_previews();
        if changed || ended || previews {
            self.refresh_board();
        }
    }

    /// The board `project` opens with: the shared reactions, then its own setup-only pages.
    /// The first time (no shared file yet), every setup's pages become shared.
    pub(super) fn with_shared_reactions(&mut self, mut project: Project) -> Project {
        let path = self.paths.reactions();
        let shared = match shared::read(&path) {
            Ok(Some(board)) => board,
            Ok(None) => self.merge_setup_reactions(&project.soundboard, &path),
            Err(e) => {
                // Kept aside, and made again from the setups.
                tracing::warn!(error = %e, "shared reactions couldn't be read");
                let _ = std::fs::rename(&path, path.with_extension("broken.json"));
                self.merge_setup_reactions(&project.soundboard, &path)
            }
        };
        project.soundboard = shared::combine(&shared, &project.soundboard);
        self.board_ui.shared = Some(shared::shared_part(&project.soundboard));
        project
    }

    /// Makes the shared file from the pages of the setup being opened and every other setup.
    fn merge_setup_reactions(&self, opening: &Soundboard, path: &std::path::Path) -> Soundboard {
        let mut board = Soundboard::default();
        shared::merge_into(&mut board, opening);
        for name in self.setup_list() {
            let file = self.setup_path(&name);
            if file == self.collection {
                continue;
            }
            match persist::load(&file) {
                Ok(l) => shared::merge_into(&mut board, &l.project.soundboard),
                Err(e) => tracing::warn!(setup = %name, error = %e, "setup's reactions not read"),
            }
        }
        match shared::write(path, &board) {
            Ok(()) => tracing::info!(
                pads = board.pads().count(),
                "reactions shared by every setup"
            ),
            Err(e) => tracing::warn!(error = %e, "shared reactions couldn't be saved"),
        }
        board
    }

    /// Saves the board's shared pages when they changed.
    fn write_shared_reactions(&mut self, board: &Soundboard) {
        let part = shared::shared_part(board);
        if self.board_ui.shared.as_ref() == Some(&part) {
            return;
        }
        match shared::write(&self.paths.reactions(), &part) {
            Ok(()) => self.board_ui.shared = Some(part),
            Err(e) => self.toast(format!("Reactions couldn't be saved: {e}"), true),
        }
    }

    fn picture(&mut self, pad: &Pad) -> Option<slint::Image> {
        let file = pad.visual.as_ref()?.file.clone();
        if !PICTURES.contains(&ext(&file).as_str()) {
            return None;
        }
        self.board_ui
            .pictures
            .entry(file.clone())
            .or_insert_with(|| slint::Image::load_from_path(std::path::Path::new(&file)).ok())
            .clone()
    }

    /// What `file` looks like in the editor: the picture, or a frame of a video (or of a
    /// picture Slint can't open, such as WebP), made in the background the first time.
    fn preview(&mut self, file: &str) -> Option<slint::Image> {
        if let Some(p) = self.board_ui.previews.get(file) {
            return p.clone();
        }
        if PICTURES.contains(&ext(file).as_str())
            && let Ok(image) = slint::Image::load_from_path(std::path::Path::new(file))
        {
            self.board_ui
                .previews
                .insert(file.to_owned(), Some(image.clone()));
            return Some(image);
        }
        self.board_ui.previews.insert(file.to_owned(), None);
        let tx = self.board_ui.frames.get_or_insert_with(channel).0.clone();
        let file = file.to_owned();
        let _ = std::thread::Builder::new()
            .name("pad-preview".into())
            .spawn(move || {
                let made = preview_frame(&file);
                let _ = tx.send((file, made));
            });
        None
    }

    /// Takes the video frames made since the last tick. True when there were any.
    fn take_previews(&mut self) -> bool {
        let Some((_, rx)) = &self.board_ui.frames else {
            return false;
        };
        let made: Vec<_> = rx.try_iter().collect();
        for (file, jpeg) in &made {
            let image = jpeg
                .as_ref()
                .and_then(|p| slint::Image::load_from_path(p).ok());
            if let Some(p) = jpeg {
                let _ = std::fs::remove_file(p);
            }
            self.board_ui.previews.insert(file.clone(), image);
        }
        !made.is_empty()
    }

    fn pad_row(&mut self, pad: &Pad) -> PadRow {
        let picture = if pad.icon.is_empty() {
            self.picture(pad)
        } else {
            None
        };
        PadRow {
            id: pad.id.to_string().into(),
            name: pad.name.clone().into(),
            icon: pad.icon.clone().into(),
            color: color(pad.color),
            has_picture: picture.is_some(),
            picture: picture.unwrap_or_default(),
            playing: self.board.is_playing(pad.id),
            hotkey: if pad.hotkey.is_empty() {
                String::new()
            } else {
                pad.hotkey.to_string()
            }
            .into(),
            empty: pad.sound.is_none() && pad.visual.is_none(),
        }
    }

    /// Shows the board: the panel's page and pads, and the editor while it is open.
    pub(super) fn refresh_board(&mut self) {
        let Some(w) = self.window() else {
            return;
        };
        let board = self.soundboard();
        if self.board_ui.page >= board.pages.len() {
            self.board_ui.page = board.pages.len().saturating_sub(1);
        }
        let page = self.board_ui.page;
        let pads: Vec<Pad> = board
            .pages
            .get(page)
            .map(|p| p.pads.clone())
            .unwrap_or_default();
        let rows: Vec<PadRow> = pads.iter().map(|p| self.pad_row(p)).collect();
        let pages: Vec<SharedString> = board.pages.iter().map(|p| p.name.clone().into()).collect();
        w.set_board_pads(ModelRc::new(VecModel::from(rows.clone())));
        w.set_board_pages(ModelRc::new(VecModel::from(pages.clone())));
        w.set_board_page(page as i32);
        // The pictures of pads no longer on the board are let go.
        let files: Vec<String> = board
            .pads()
            .filter_map(|p| p.visual.as_ref().map(|v| v.file.clone()))
            .collect();
        self.board_ui.pictures.retain(|f, _| files.contains(f));
        self.board_ui.previews.retain(|f, _| files.contains(f));

        if !self.board_ui.editing {
            if w.get_board_form().open {
                w.set_board_form(BoardForm::default());
            }
            return;
        }
        if self.board_ui.pad.is_some_and(|id| board.find(id).is_none()) {
            self.board_ui.pad = None;
            if self.board_ui.recording == Some(Recording::Pad) {
                self.board_ui.recording = None;
            }
        }
        let visual = self
            .board_ui
            .pad
            .and_then(|id| board.find(id))
            .and_then(|p| p.visual.as_ref().map(|v| v.file.clone()));
        let preview = visual.and_then(|f| self.preview(&f));
        let pad = self
            .board_ui
            .pad
            .and_then(|id| board.find(id))
            .map(|pad| self.pad_form(&board, pad, preview))
            .unwrap_or_default();
        w.set_board_form(BoardForm {
            open: true,
            pages: ModelRc::new(VecModel::from(pages)),
            page: page as i32,
            page_setup_only: board.pages.get(page).is_some_and(|p| p.setup_only),
            setup_name: self.collection_name().into(),
            pads: ModelRc::new(VecModel::from(rows)),
            colors: ModelRc::new(VecModel::from(
                COLORS.iter().map(|c| color(*c)).collect::<Vec<_>>(),
            )),
            pad,
            stop_hotkey: if board.stop_hotkey.is_empty() {
                String::new()
            } else {
                board.stop_hotkey.to_string()
            }
            .into(),
            recording_stop: self.board_ui.recording == Some(Recording::StopAll),
            note: self.board_ui.note.clone().into(),
        });
    }

    fn pad_form(&self, board: &Soundboard, pad: &Pad, preview: Option<slint::Image>) -> PadForm {
        let snapshot = self.engine.as_ref().map(|e| e.snapshot());
        // The first canvas that shows the visual (the preview's shape).
        let canvas_aspect = snapshot
            .as_ref()
            .and_then(|s| {
                s.canvases
                    .iter()
                    .find(|c| pad.visual.as_ref().is_none_or(|v| v.shows_on(c.id)))
            })
            .map_or(0.5625, |c| c.height as f32 / c.width.max(1) as f32);
        let canvases: Vec<PadCanvas> = snapshot
            .as_ref()
            .map(|s| {
                s.canvases
                    .iter()
                    .map(|c| PadCanvas {
                        name: c.name.clone().into(),
                        on: pad.visual.as_ref().is_none_or(|v| v.shows_on(c.id)),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (page, index) = board.position(pad.id).unwrap_or((0, 0));
        let count = board.pages.get(page).map_or(0, |p| p.pads.len());
        let sound = pad.sound.as_ref();
        let visual = pad.visual.as_ref();
        PadForm {
            id: pad.id.to_string().into(),
            name: pad.name.clone().into(),
            icon: pad.icon.clone().into(),
            color: COLORS
                .iter()
                .position(|c| *c == pad.color)
                .map_or(-1, |i| i as i32),
            sound: sound.map(|s| file_name(&s.file)).unwrap_or_default().into(),
            volume: sound.map_or(0.8, |s| s.volume),
            start: sound.map_or(0.0, |s| s.start),
            end: sound.map_or(0.0, |s| s.end),
            hear: HEAR.iter().position(|h| *h == pad.hear).unwrap_or(0) as i32,
            visual: visual
                .map(|v| file_name(&v.file))
                .unwrap_or_default()
                .into(),
            has_preview: preview.is_some(),
            preview: preview.unwrap_or_default(),
            canvas_aspect,
            place: visual
                .and_then(|v| Place::ALL.iter().position(|p| *p == v.place))
                .unwrap_or(4) as i32,
            size: visual.map_or(35.0, |v| (v.size * 100.0).round()),
            seconds: visual.map_or(0.0, |v| v.seconds),
            animation: visual
                .and_then(|v| ANIMATIONS.iter().position(|a| *a == v.animation))
                .unwrap_or(1) as i32,
            canvases: ModelRc::new(VecModel::from(canvases)),
            again: AGAIN.iter().position(|a| *a == pad.again).unwrap_or(0) as i32,
            hotkey: if pad.hotkey.is_empty() {
                String::new()
            } else {
                pad.hotkey.to_string()
            }
            .into(),
            recording: self.board_ui.recording == Some(Recording::Pad),
            page: page as i32,
            can_earlier: index > 0,
            can_later: index + 1 < count,
        }
    }

    /// Opens the editor (with a first page when the board has none).
    pub(super) fn open_board_editor(&mut self) {
        if self.engine.is_none() {
            return;
        }
        self.board_ui.editing = true;
        self.board_ui.note.clear();
        if self.soundboard().pages.is_empty() {
            self.change_board(|b, _| b.pages.push(PadPage::new("Sounds")));
        }
        self.refresh_board();
    }

    /// Adds a pad per sound, picture or video file to the page shown. Returns how many.
    fn add_pad_files(&mut self, files: &[PathBuf]) -> usize {
        let pads: Vec<Pad> = files
            .iter()
            .filter_map(|f| Pad::from_file(&f.to_string_lossy()))
            .collect();
        let n = pads.len();
        if n == 0 {
            return 0;
        }
        let first = pads[0].id;
        self.change_board(move |b, page| {
            if b.pages.is_empty() {
                b.pages.push(PadPage::new("Sounds"));
            }
            let used = b.pads().count();
            let last = b.pages.len() - 1;
            let page = &mut b.pages[page.min(last)];
            for (i, mut pad) in pads.into_iter().enumerate() {
                pad.color = COLORS[(used + i) % COLORS.len()];
                page.pads.push(pad);
            }
        });
        if self.board_ui.editing {
            self.board_ui.pad = Some(first);
            self.refresh_board();
        }
        n
    }

    /// A file dropped on the window: a pad, while the soundboard is open.
    pub(super) fn dropped_file(&mut self, path: PathBuf) {
        let open = self.board_ui.editing || self.window().is_some_and(|w| w.get_board_open());
        if !open {
            return;
        }
        let name = file_name(&path.to_string_lossy());
        if self.add_pad_files(std::slice::from_ref(&path)) == 0 {
            self.toast(
                format!("{name} isn't a sound, picture or video a pad can play"),
                true,
            );
            return;
        }
        self.board_ui.note = format!("Added “{name}”.");
        self.refresh_board();
    }

    /// The soundboard panel's and editor's buttons.
    pub(super) fn board_act(&mut self, what: &str, value: &str) {
        let index = value.parse::<usize>().ok();
        let pad_id = || uuid::Uuid::parse_str(value).ok().map(PadId);
        match what {
            "play" => {
                if let Some(id) = pad_id()
                    && let Err(e) = self.play_pad_now(id)
                {
                    self.toast(e, true);
                }
            }
            "stop-all" => self.stop_all_pads(),
            "edit" => self.open_board_editor(),
            "close" => {
                self.board_ui.editing = false;
                self.board_ui.recording = None;
                self.refresh_board();
            }
            "page" => {
                if let Some(i) = index {
                    self.board_ui.page = i;
                    let board = self.soundboard();
                    if self
                        .board_ui
                        .pad
                        .and_then(|id| board.position(id))
                        .is_some_and(|(p, _)| p != i)
                    {
                        self.board_ui.pad = None;
                    }
                    self.refresh_board();
                }
            }
            "page-add" => {
                let n = self.soundboard().pages.len();
                self.change_board(|b, _| b.pages.push(PadPage::new(format!("Page {}", n + 1))));
                self.board_ui.page = n;
                self.board_ui.pad = None;
                self.refresh_board();
            }
            "page-remove" => self.change_board(|b, page| {
                if b.pages.len() > 1 && page < b.pages.len() {
                    b.pages.remove(page);
                }
            }),
            "page-setup-only" => {
                let on = value == "1";
                self.change_board(move |b, page| {
                    if let Some(p) = b.pages.get_mut(page) {
                        p.setup_only = on;
                    }
                });
            }
            "page-rename" => {
                let name = value.trim().to_owned();
                if !name.is_empty() {
                    self.change_board(|b, page| {
                        if let Some(p) = b.pages.get_mut(page) {
                            p.name = name;
                        }
                    });
                }
            }
            "select" => {
                self.board_ui.pad = pad_id();
                self.board_ui.recording = None;
                self.refresh_board();
            }
            "add" => {
                let used = self.soundboard().pads().count();
                let mut pad = Pad::new(format!("Pad {}", used + 1));
                pad.color = COLORS[used % COLORS.len()];
                let id = pad.id;
                self.change_board(move |b, page| {
                    if b.pages.is_empty() {
                        b.pages.push(PadPage::new("Sounds"));
                    }
                    let n = b.pages.len();
                    b.pages[page.min(n - 1)].pads.push(pad);
                });
                self.board_ui.pad = Some(id);
                self.refresh_board();
            }
            "add-files" => {
                let mut kinds: Vec<&str> = SOUND_FILES.to_vec();
                kinds.extend_from_slice(VISUAL_FILES);
                if let Some(files) = crate::file_dialog::new()
                    .set_title("Sounds, pictures or videos for new pads")
                    .add_filter("Sounds, pictures and videos", &kinds)
                    .pick_files()
                {
                    let n = self.add_pad_files(&files);
                    self.board_ui.note = format!("Added {n} pad{}.", if n == 1 { "" } else { "s" });
                    self.refresh_board();
                }
            }
            "import" => self.import_board(),
            "share" => self.share_board(),
            "stop-hotkey" => {
                self.board_ui.recording = Some(Recording::StopAll);
                self.refresh_board();
            }
            "stop-hotkey-clear" => self.change_board(|b, _| b.stop_hotkey = Chord::default()),
            _ => {}
        }
    }

    fn import_board(&mut self) {
        let Some(file) = crate::file_dialog::new()
            .set_title("Import reactions")
            .add_filter("Clutch reactions", &[archive::EXTENSION])
            .pick_file()
        else {
            return;
        };
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "board".into());
        // Each import unpacks into a folder of its own, next to the setups.
        let media = self.paths.soundboard().join(format!(
            "{stem}-{}",
            &uuid::Uuid::now_v7().simple().to_string()[..8]
        ));
        match archive::read(&file, &media) {
            Ok(pages) => {
                let n = pages.len();
                let pads: usize = pages.iter().map(|p| p.pads.len()).sum();
                let first = self.soundboard().pages.len();
                self.change_board(move |b, _| b.pages.extend(pages));
                self.board_ui.page = first;
                self.board_ui.pad = None;
                self.board_ui.note = format!(
                    "Imported {n} page{} with {pads} pad{}.",
                    if n == 1 { "" } else { "s" },
                    if pads == 1 { "" } else { "s" }
                );
                self.refresh_board();
            }
            Err(e) => self.toast(format!("Those reactions couldn't be imported: {e}"), true),
        }
    }

    fn share_board(&mut self) {
        let board = self.soundboard();
        if board.pads().next().is_none() {
            self.toast("Add a reaction before sharing".into(), true);
            return;
        }
        let Some(mut file) = crate::file_dialog::new()
            .set_title("Share reactions")
            .set_file_name(format!("{}.{}", self.collection_stem(), archive::EXTENSION))
            .add_filter("Clutch reactions", &[archive::EXTENSION])
            .save_file()
        else {
            return;
        };
        if file.extension().is_none() {
            file.set_extension(archive::EXTENSION);
        }
        match archive::write(&board.pages, &file) {
            Ok(missing) if missing.is_empty() => {
                self.board_ui.note = format!("Saved {}.", file_name(&file.to_string_lossy()));
            }
            Ok(missing) => {
                self.board_ui.note = format!(
                    "Saved {}, without {} file{} that couldn't be found.",
                    file_name(&file.to_string_lossy()),
                    missing.len(),
                    if missing.len() == 1 { "" } else { "s" }
                );
            }
            Err(e) => self.toast(format!("The reactions couldn't be saved: {e}"), true),
        }
        self.refresh_board();
    }

    /// The open setup's name, for file names.
    fn collection_stem(&self) -> String {
        self.collection
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Reactions".into())
    }

    /// The editor's fields for the chosen pad.
    pub(super) fn pad_set(&mut self, key: &str, text: &str, value: f32) {
        let Some(id) = self.board_ui.pad else {
            return;
        };
        let i = value.round().max(0.0) as usize;
        let pick = |title: &str, name: &str, kinds: &[&str]| {
            crate::file_dialog::new()
                .set_title(title)
                .add_filter(name, kinds)
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned())
        };
        match key {
            "test" => {
                if let Err(e) = self.play_pad_now(id) {
                    self.toast(e, true);
                }
                return;
            }
            "hotkey" => {
                self.board_ui.recording = Some(Recording::Pad);
                self.refresh_board();
                return;
            }
            "delete" => {
                self.stop_pad(id);
                self.board_ui.pad = None;
                self.change_board(|b, _| {
                    for p in &mut b.pages {
                        p.pads.retain(|x| x.id != id);
                    }
                });
                return;
            }
            "move" => {
                let up = value < 0.0;
                self.change_board(|b, _| {
                    let Some((page, at)) = b.position(id) else {
                        return;
                    };
                    let pads = &mut b.pages[page].pads;
                    if up && at > 0 {
                        pads.swap(at, at - 1);
                    } else if !up && at + 1 < pads.len() {
                        pads.swap(at, at + 1);
                    }
                });
                return;
            }
            "page" => {
                self.change_board(|b, _| {
                    let Some((page, at)) = b.position(id) else {
                        return;
                    };
                    if page == i || i >= b.pages.len() {
                        return;
                    }
                    let pad = b.pages[page].pads.remove(at);
                    b.pages[i].pads.push(pad);
                });
                self.board_ui.page = i;
                self.refresh_board();
                return;
            }
            _ => {}
        }
        // Choosing a file happens before the change, so the dialog isn't inside it.
        let chosen = match key {
            "sound-choose" => match pick("Sound for the pad", "Sounds", SOUND_FILES) {
                Some(f) => Some(f),
                None => return,
            },
            "visual-choose" => match pick(
                "Picture or video for the pad",
                "Pictures and videos",
                VISUAL_FILES,
            ) {
                Some(f) => Some(f),
                None => return,
            },
            _ => None,
        };
        let canvases: Vec<CanvasId> = self
            .engine
            .as_ref()
            .map(|e| e.snapshot().canvases.iter().map(|c| c.id).collect())
            .unwrap_or_default();
        let text = text.to_owned();
        let key = key.to_owned();
        self.change_board(move |b, _| {
            let Some(pad) = b.find_mut(id) else {
                return;
            };
            match key.as_str() {
                "name" => pad.name = text,
                "icon" => pad.icon = text.chars().take(4).collect(),
                "color" => {
                    if let Some(c) = COLORS.get(i) {
                        pad.color = *c;
                    }
                }
                "sound-choose" => {
                    let file = chosen.unwrap_or_default();
                    match &mut pad.sound {
                        Some(s) => {
                            s.file = file;
                            s.start = 0.0;
                            s.end = 0.0;
                        }
                        None => pad.sound = Some(PadSound::new(file)),
                    }
                }
                "sound-remove" => pad.sound = None,
                "volume" => {
                    if let Some(s) = &mut pad.sound {
                        s.volume = value.clamp(0.0, 1.0);
                    }
                }
                "start" => {
                    if let Some(s) = &mut pad.sound {
                        s.start = value.max(0.0);
                    }
                }
                "end" => {
                    if let Some(s) = &mut pad.sound {
                        s.end = value.max(0.0);
                    }
                }
                "hear" => pad.hear = HEAR.get(i).copied().unwrap_or_default(),
                "visual-choose" => {
                    let file = chosen.unwrap_or_default();
                    match &mut pad.visual {
                        Some(v) => v.file = file,
                        None => pad.visual = Some(PadVisual::new(file)),
                    }
                }
                "visual-remove" => pad.visual = None,
                "again" => pad.again = AGAIN.get(i).copied().unwrap_or_default(),
                "hotkey-clear" => pad.hotkey = Chord::default(),
                _ => {}
            }
            let Some(v) = &mut pad.visual else {
                return;
            };
            match key.as_str() {
                "place" => v.place = Place::ALL.get(i).copied().unwrap_or_default(),
                "size" => v.size = (value / 100.0).clamp(0.05, 1.0),
                "seconds" => v.seconds = value.clamp(0.0, 120.0),
                "animation" => v.animation = ANIMATIONS.get(i).copied().unwrap_or_default(),
                // +n turns canvas n on, -n off (none chosen means all).
                "canvas" => {
                    let n = value.abs().round() as usize;
                    let Some(canvas) = n.checked_sub(1).and_then(|k| canvases.get(k)) else {
                        return;
                    };
                    let mut on: Vec<CanvasId> = canvases
                        .iter()
                        .copied()
                        .filter(|c| v.shows_on(*c))
                        .collect();
                    if value > 0.0 {
                        if !on.contains(canvas) {
                            on.push(*canvas);
                        }
                    } else {
                        on.retain(|c| c != canvas);
                    }
                    // Off everywhere isn't kept: the visual would never show.
                    if on.is_empty() {
                        return;
                    }
                    v.canvases = if on.len() == canvases.len() {
                        Vec::new()
                    } else {
                        on
                    };
                }
                _ => {}
            }
        });
    }

    /// A key press while a soundboard hotkey is being recorded.
    pub(super) fn board_key(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) {
        let Some(target) = self.board_ui.recording else {
            return;
        };
        let chord = match self.recorded_hotkey(text, ctrl, alt, shift, meta) {
            Recorded::Listening => return,
            Recorded::Cancelled => {
                self.board_ui.recording = None;
                self.refresh_board();
                return;
            }
            Recorded::Chord(c) => c,
        };
        self.board_ui.recording = None;
        match target {
            Recording::StopAll => self.change_board(|b, _| b.stop_hotkey = chord),
            Recording::Pad => {
                if let Some(id) = self.board_ui.pad {
                    self.change_board(|b, _| {
                        if let Some(p) = b.find_mut(id) {
                            p.hotkey = chord;
                        }
                    });
                }
            }
        }
    }
}
