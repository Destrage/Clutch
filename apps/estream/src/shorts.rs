//! Make a short (the `add-quick-shorts` change): one part of one clip between a template's intro
//! and outro, previewed, then saved, uploaded to YouTube or handed to another platform's upload
//! page. A short is a montage: it's saved with the montages and opens in the montage editor.
//!
//! Export and upload run on their own threads; [`ShortUi::tick`] picks up the results.

use crate::montage::{Job, duration_of, file_name, framing_at, framing_index, spawn, unique};
use crate::short_overlay;
use crate::ui::{PropRow, ShortForm};
use crate::youtube_upload::{self, UploadError, VideoDetails};
use estream_gpu::GpuContext;
use estream_montage::export::{ExportError, ExportOptions, ExportPreset};
use estream_montage::preview::Preview;
use estream_montage::render::RenderError;
use estream_montage::short::{self, Privacy, ShortSource, ShortTemplate};
use estream_montage::{Montage, Overlay, Span};
use estream_project::Variable;
use slint::{Image, Model, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;

/// What the app should do after a short panel action.
pub enum Effect {
    Toast(String, bool),
    /// Templates were added, changed or removed (or the default changed): save them.
    SaveTemplates(Vec<ShortTemplate>, u64),
    /// Open this montage in the montage editor (the panel has closed).
    OpenEditor(PathBuf, Box<Montage>),
    /// Show Settings → Stream to connect YouTube.
    ConnectYouTube,
}

/// What the panel needs from the app.
pub struct Ctx<'a> {
    pub gpu: &'a GpuContext,
    /// Where shorts are saved (as montages) and exported.
    pub montages: PathBuf,
    pub youtube: &'a crate::youtube::Session,
}

/// The clip a short is made from.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    pub title: String,
    pub game: Option<String>,
    pub created: chrono::DateTime<chrono::Local>,
    pub duration: f64,
    /// Event times in the clip (seconds).
    pub events: Vec<f64>,
    /// The part to use to start with (the clip's trim range).
    pub start: f64,
    pub end: f64,
}

/// Another platform's upload page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    TikTok,
    Instagram,
    Facebook,
}

impl Platform {
    fn from_action(action: &str) -> Option<Platform> {
        match action {
            "tiktok" => Some(Platform::TikTok),
            "instagram" => Some(Platform::Instagram),
            "facebook" => Some(Platform::Facebook),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Platform::TikTok => "TikTok",
            Platform::Instagram => "Instagram",
            Platform::Facebook => "Facebook",
        }
    }

    pub fn upload_url(self) -> &'static str {
        match self {
            Platform::TikTok => "https://www.tiktok.com/upload",
            Platform::Instagram => "https://www.instagram.com/",
            Platform::Facebook => "https://www.facebook.com/reels/create",
        }
    }

    /// Where to drop the file on that page.
    fn hint(self) -> &'static str {
        match self {
            Platform::TikTok => "choose the file on TikTok's upload page",
            Platform::Instagram => "use Create → Post on Instagram and choose the file",
            Platform::Facebook => "choose the file on Facebook's reel page",
        }
    }
}

/// Where an export is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    Save,
    YouTube,
    Other(Platform),
}

/// The line under the share buttons.
#[derive(Clone, Debug, Default, PartialEq)]
enum Status {
    #[default]
    Idle,
    Done {
        text: String,
        link: Option<String>,
    },
    Failed {
        text: String,
        studio: bool,
        connect: bool,
        /// The overlay is to blame: offer to export without it.
        plain: bool,
    },
}

/// The text of a short, and which parts the user typed (those stay when the template changes).
#[derive(Clone, Debug, Default, PartialEq)]
struct Text {
    title: String,
    description: String,
    tags: String,
    privacy: Privacy,
    /// Typed by the user: title, description, tags, privacy.
    edited: [bool; 4],
}

/// The words a post goes out with on platforms without an upload from Clutch: the title, then
/// the tags as hashtags.
pub fn caption(title: &str, tags: &[String]) -> String {
    let hashtags: Vec<String> = tags
        .iter()
        .map(|t| format!("#{}", t.split_whitespace().collect::<String>()))
        .collect();
    match (title.trim(), hashtags.is_empty()) {
        (t, true) => t.to_owned(),
        ("", false) => hashtags.join(" "),
        (t, false) => format!("{t}\n\n{}", hashtags.join(" ")),
    }
}

/// Where to move a preview at `now` so the overlay has come in: `None` when it already has, or
/// there is none.
fn overlay_shows_at(montage: &Montage, now: f64) -> Option<f64> {
    /// The shipped overlays are all on screen by now.
    const IN: f64 = 1.5;
    let overlay = montage.overlay.as_ref()?;
    if montage.overlay_at(now).is_some_and(|(t, _)| t >= IN) {
        return None;
    }
    let first = match overlay.span {
        Span::Whole => 0,
        Span::Clip => montage.content().start,
    };
    let clip = *montage.layout().get(first)?;
    Some(clip.start + IN.min((clip.end - clip.start) / 2.0))
}

/// `text` with `{title}`, `{game}` and `{date}` filled, keeping its lines.
fn fill_text(text: &str, source: &Source) -> String {
    text.replace("{title}", &source.title)
        .replace("{game}", source.game.as_deref().unwrap_or(""))
        .replace("{date}", &date_of(source))
}

fn date_of(source: &Source) -> String {
    source.created.format("%b %-d, %Y").to_string()
}

/// "1080 × 1920 · 60 fps · Frosted".
fn look_of(t: &ShortTemplate) -> String {
    format!(
        "{} × {} · {} fps · {}",
        t.format.width,
        t.format.height,
        t.format.fps,
        t.framing.label()
    )
}

/// An export, and on failure what to say and whether the overlay is to blame.
type ExportJob = Job<Result<PathBuf, (String, bool)>>;

pub struct ShortUi {
    source: Option<Source>,
    templates: Vec<ShortTemplate>,
    default: u64,
    /// Index in `templates`.
    template: usize,
    text: Text,
    start: f64,
    end: f64,
    montage: Montage,
    /// The montage file, once saved (later saves overwrite it).
    saved: Option<PathBuf>,
    /// The last export and whether the short changed since.
    exported: Option<PathBuf>,
    stale: bool,
    preview: Option<Preview>,
    preview_sequence: u64,
    preview_image: Option<Image>,
    export: Option<(Share, ExportJob)>,
    /// The running or last export: where it was going, and whether it left the overlay out.
    last_share: Option<Share>,
    plain: bool,
    /// The setup's variables when the panel opened (overlay inputs start from them).
    variables: Vec<Variable>,
    overlay_rows: Rc<VecModel<PropRow>>,
    upload: Option<Job<Result<String, UploadError>>>,
    status: Status,
    /// The template editor is showing.
    editing: bool,
    /// Intro and outro lengths, read once per file.
    lengths: HashMap<PathBuf, f64>,
}

impl Default for ShortUi {
    fn default() -> Self {
        Self {
            source: None,
            templates: Vec::new(),
            default: 0,
            template: 0,
            text: Text::default(),
            start: 0.0,
            end: 0.0,
            montage: Montage::default(),
            saved: None,
            exported: None,
            stale: true,
            preview: None,
            preview_sequence: 0,
            preview_image: None,
            export: None,
            last_share: None,
            plain: false,
            variables: Vec::new(),
            overlay_rows: Rc::default(),
            upload: None,
            status: Status::Idle,
            editing: false,
            lengths: HashMap::new(),
        }
    }
}

impl ShortUi {
    pub fn is_open(&self) -> bool {
        self.source.is_some()
    }

    /// Opens the panel for `source` with the saved templates (the app makes the first one).
    pub fn open(
        &mut self,
        ctx: &Ctx<'_>,
        source: Source,
        templates: Vec<ShortTemplate>,
        default: u64,
        variables: Vec<Variable>,
    ) {
        self.close();
        self.variables = variables;
        self.start = source.start.clamp(0.0, source.duration.max(0.0));
        self.end = if source.end > self.start + 0.1 {
            source.end.min(source.duration.max(source.end))
        } else {
            source.duration
        };
        self.template = templates.iter().position(|t| t.id == default).unwrap_or(0);
        self.templates = templates;
        self.default = default;
        self.text = Text::default();
        self.source = Some(source);
        self.refill();
        self.rebuild(ctx);
        self.refresh_overlay_rows();
    }

    /// Closes the panel: stops the preview (an export or upload keeps going until it ends).
    pub fn close(&mut self) {
        if let Some(p) = &self.preview {
            p.pause();
        }
        self.preview = None;
        self.preview_image = None;
        self.source = None;
        self.saved = None;
        self.exported = None;
        self.stale = true;
        self.status = Status::Idle;
        self.editing = false;
    }

    fn busy(&self) -> bool {
        self.export.is_some() || self.upload.is_some()
    }

    fn current(&self) -> Option<&ShortTemplate> {
        self.templates.get(self.template)
    }

    /// Fills the text the user hasn't typed from the template.
    fn refill(&mut self) {
        let (Some(t), Some(s)) = (self.templates.get(self.template), &self.source) else {
            return;
        };
        let [title, description, tags, privacy] = self.text.edited;
        if !title {
            self.text.title = short::fill_title(&t.title, &s.title, s.game.as_deref(), &date_of(s));
        }
        if !description {
            self.text.description = fill_text(&t.description, s);
        }
        if !tags {
            self.text.tags = t.tags.clone();
        }
        if !privacy {
            self.text.privacy = t.privacy;
        }
    }

    fn length_of(&mut self, path: Option<&PathBuf>) -> f64 {
        let Some(path) = path.filter(|p| p.is_file()) else {
            return 0.0;
        };
        *self
            .lengths
            .entry(path.clone())
            .or_insert_with(|| duration_of(path))
    }

    /// Makes the montage again from the template and the part of the clip, and shows it.
    fn rebuild(&mut self, ctx: &Ctx<'_>) {
        let (Some(t), Some(s)) = (self.current().cloned(), self.source.clone()) else {
            return;
        };
        let mut t = t;
        t.overlay = t
            .overlay
            .map(|o| short_overlay::filled(&o, &|text| fill_text(text, &s)));
        let intro_secs = self.length_of(t.intro.as_ref());
        let outro_secs = self.length_of(t.outro.as_ref());
        let name = if self.text.title.trim().is_empty() {
            s.title.clone()
        } else {
            self.text.title.trim().to_owned()
        };
        self.montage = short::build(
            &t,
            &ShortSource {
                name: &name,
                clip: &s.path,
                start: self.start,
                end: self.end,
                events: &s.events,
                intro_secs,
                outro_secs,
            },
        );
        self.stale = true;
        let montage = Arc::new(self.montage.clone());
        match &mut self.preview {
            Some(p) => p.set_montage(montage),
            None => {
                self.preview = Some(Preview::start(
                    ctx.gpu,
                    montage,
                    short_overlay::PageLayer::boxed(),
                ));
                self.preview_sequence = 0;
            }
        }
    }

    /// A template changed (edited, added, removed or made the default): save the list.
    fn templates_changed(&mut self, ctx: &Ctx<'_>) -> Vec<Effect> {
        self.refill();
        self.rebuild(ctx);
        self.refresh_overlay_rows();
        vec![Effect::SaveTemplates(self.templates.clone(), self.default)]
    }

    fn edit_template(
        &mut self,
        ctx: &Ctx<'_>,
        change: impl FnOnce(&mut ShortTemplate),
    ) -> Vec<Effect> {
        let Some(t) = self.templates.get_mut(self.template) else {
            return Vec::new();
        };
        change(t);
        self.templates_changed(ctx)
    }

    /// Fills the overlay's fields for the template in use. Rows are changed in place, so the
    /// field being typed in keeps the focus.
    fn refresh_overlay_rows(&self) {
        let overlay = self.current().and_then(|t| t.overlay.as_ref());
        let rows: Vec<PropRow> = overlay
            .and_then(|o| short_overlay::manifest(&o.page).ok().map(|m| (o, m)))
            .map(|(o, m)| {
                m.properties()
                    .iter()
                    .map(|p| crate::app::prop_row(p, o.values.get(&p.key).unwrap_or(&p.default)))
                    .collect()
            })
            .unwrap_or_default();
        let model = &self.overlay_rows;
        let same = model.row_count() == rows.len()
            && rows
                .iter()
                .enumerate()
                .all(|(i, r)| model.row_data(i).is_some_and(|old| old.key == r.key));
        if !same {
            model.set_vec(rows);
            return;
        }
        for (i, row) in rows.into_iter().enumerate() {
            // Lists of options compare by identity: keep the old one.
            let old = model.row_data(i).unwrap_or_default();
            let row = PropRow {
                options: old.options.clone(),
                stops: old.stops.clone(),
                bind_choices: old.bind_choices.clone(),
                ..row
            };
            if row != old {
                model.set_row_data(i, row);
            }
        }
    }

    /// Puts overlay page `page` on the template (`None` takes it off). Inputs it shares with
    /// the last overlay keep their values; others start from the setup's variables.
    fn set_overlay(&mut self, ctx: &Ctx<'_>, page: Option<String>) -> Vec<Effect> {
        let overlay = match page {
            None => None,
            Some(page) => {
                let manifest = match short_overlay::manifest(&page) {
                    Ok(m) => m,
                    Err(e) => {
                        return vec![Effect::Toast(
                            format!("The page's clutch.json can't be read: {e}"),
                            true,
                        )];
                    }
                };
                let before = self.current().and_then(|t| t.overlay.as_ref());
                Some(Overlay {
                    values: short_overlay::starting_values(&manifest, before, &self.variables),
                    span: before.map(|o| o.span).unwrap_or_default(),
                    page,
                })
            }
        };
        let effects = self.edit_template(ctx, |t| t.overlay = overlay);
        // Most overlays come in from nothing: a paused preview moves on to where this one shows.
        if let Some(p) = self.preview.as_ref().filter(|p| !p.is_playing())
            && let Some(at) = overlay_shows_at(&self.montage, p.position())
        {
            p.seek(at);
        }
        effects
    }

    fn set_overlay_value(
        &mut self,
        ctx: &Ctx<'_>,
        key: &str,
        value: serde_json::Value,
    ) -> Vec<Effect> {
        self.edit_template(ctx, |t| {
            if let Some(o) = &mut t.overlay {
                o.values.insert(key.to_owned(), value);
            }
        })
    }

    /// The overlay input stored as `key`, as a setting.
    fn overlay_property(&self, key: &str) -> Option<estream_engine::Property> {
        let overlay = self.current()?.overlay.as_ref()?;
        let manifest = short_overlay::manifest(&overlay.page).ok()?;
        manifest.properties().into_iter().find(|p| p.key == key)
    }

    /// The template editor's overlay controls.
    fn overlay_action(&mut self, ctx: &Ctx<'_>, field: &str, i: usize, v: f32) -> Vec<Effect> {
        use estream_engine::PropKind;
        let (action, key) = field.split_once(':').unwrap_or((field, ""));
        match action {
            "overlay" => {
                let shipped = short_overlay::SHIPPED.len();
                if i == 0 {
                    return self.set_overlay(ctx, None);
                }
                if let Some(page) = short_overlay::shipped_page(i - 1) {
                    return self.set_overlay(ctx, Some(page));
                }
                if i == shipped + 1 {
                    let picked = crate::file_dialog::new()
                        .set_title("Choose an overlay page")
                        .add_filter("Web pages", &["html", "htm"])
                        .pick_file();
                    if let Some(path) = picked {
                        return self.set_overlay(ctx, Some(path.to_string_lossy().into_owned()));
                    }
                }
            }
            "overlay-span" => {
                let span = if i == 1 { Span::Whole } else { Span::Clip };
                return self.edit_template(ctx, |t| {
                    if let Some(o) = &mut t.overlay {
                        o.span = span;
                    }
                });
            }
            "overlay-customize" => {
                let Some(page) = self
                    .current()
                    .and_then(|t| t.overlay.as_ref())
                    .map(|o| o.page.clone())
                else {
                    return Vec::new();
                };
                let Some(into) = crate::file_dialog::new()
                    .set_title("Choose where to put the page's folder")
                    .pick_folder()
                else {
                    return Vec::new();
                };
                match short_overlay::customize(&page, &into) {
                    Ok(copy) => {
                        if let Err(e) = crate::shell::reveal(&copy) {
                            tracing::warn!(error = %e, "showing the overlay page");
                        }
                        return self.set_overlay(ctx, Some(copy.to_string_lossy().into_owned()));
                    }
                    Err(e) => {
                        return vec![Effect::Toast(format!("Couldn't copy the page: {e}"), true)];
                    }
                }
            }
            "overlay-flag" => return self.set_overlay_value(ctx, key, (i == 1).into()),
            "overlay-number" => {
                // Two decimals, so 0.05 stays 0.05 (the slider's value is an f32).
                let v = (f64::from(v) * 100.0).round() / 100.0;
                return self.set_overlay_value(ctx, key, v.into());
            }
            "overlay-index" => {
                if let Some(PropKind::Select { options }) =
                    self.overlay_property(key).map(|p| p.kind)
                    && let Some(o) = options.get(i)
                {
                    return self.set_overlay_value(ctx, key, o.value.clone());
                }
            }
            "overlay-browse" => {
                let Some(PropKind::Path { filters }) = self.overlay_property(key).map(|p| p.kind)
                else {
                    return Vec::new();
                };
                let filters: Vec<&str> = filters.iter().map(String::as_str).collect();
                let mut dialog = crate::file_dialog::new().set_title("Choose a file");
                if !filters.is_empty() {
                    dialog = dialog.add_filter("Supported files", &filters);
                }
                if let Some(path) = dialog.pick_file() {
                    let path = path.to_string_lossy().into_owned();
                    return self.set_overlay_value(ctx, key, path.into());
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// Sets a text, file or color input from what was typed or picked.
    fn overlay_text(&mut self, ctx: &Ctx<'_>, key: &str, text: &str) -> Vec<Effect> {
        use estream_engine::PropKind;
        let value = match self.overlay_property(key).map(|p| p.kind) {
            None => return Vec::new(),
            Some(PropKind::Color) => match crate::app::parse_hex_color(text) {
                Some(c) => serde_json::to_value(c).unwrap_or_default(),
                None => {
                    return vec![Effect::Toast(
                        "Use a color like #ff8800 or #ff880080".into(),
                        true,
                    )];
                }
            },
            Some(_) => text.into(),
        };
        self.set_overlay_value(ctx, key, value)
    }

    /// Saves the short as a montage file (the same file each time).
    fn save_montage(&mut self, ctx: &Ctx<'_>) -> Result<PathBuf, String> {
        let path = match &self.saved {
            Some(p) => p.clone(),
            None => {
                std::fs::create_dir_all(&ctx.montages).map_err(|e| e.to_string())?;
                unique(
                    &ctx.montages,
                    &self.montage.name,
                    estream_montage::model::EXTENSION,
                )
            }
        };
        self.montage.save(&path).map_err(|e| e.to_string())?;
        self.saved = Some(path.clone());
        Ok(path)
    }

    fn share(&mut self, ctx: &Ctx<'_>, share: Share) -> Vec<Effect> {
        self.share_as(ctx, share, false)
    }

    /// Exports the short (unless the last export is still current), then shares it. `plain`
    /// leaves its overlay out of the file.
    fn share_as(&mut self, ctx: &Ctx<'_>, share: Share, plain: bool) -> Vec<Effect> {
        if self.busy() || self.source.is_none() {
            return Vec::new();
        }
        if share == Share::YouTube && ctx.youtube.account().is_none() {
            self.status = Status::Failed {
                text: UploadError::NotConnected.message(),
                studio: false,
                connect: true,
                plain: false,
            };
            return Vec::new();
        }
        self.status = Status::Idle;
        if let Err(e) = self.save_montage(ctx) {
            return vec![Effect::Toast(format!("Couldn't save the short: {e}"), true)];
        }
        if !self.stale
            && !plain
            && let Some(path) = self.exported.clone().filter(|p| p.is_file())
        {
            return self.exported(ctx, share, path);
        }
        if let Some(p) = &self.preview {
            p.pause();
        }
        let mut montage = self.montage.clone();
        if plain {
            montage.overlay = None;
        }
        self.last_share = Some(share);
        self.plain = plain;
        let path = unique(&ctx.montages, &montage.name, "mp4");
        let options = ExportOptions {
            preset: ExportPreset::Source,
            ..ExportOptions::new(&path)
        };
        let gpu = ctx.gpu.clone();
        self.export = spawn("estream-short-export", move |p| {
            crate::montage::export(&gpu, &montage, &options, p).map_err(|e| {
                let overlay = matches!(e, ExportError::Render(RenderError::Overlay(_)));
                (e.to_string(), overlay)
            })
        })
        .map(|job| (share, job));
        Vec::new()
    }

    /// The export is ready: show it, upload it or hand it to another platform.
    fn exported(&mut self, ctx: &Ctx<'_>, share: Share, path: PathBuf) -> Vec<Effect> {
        let mut effects = Vec::new();
        match share {
            Share::Save => {
                if let Err(e) = crate::shell::reveal(&path) {
                    tracing::warn!(error = %e, "showing the short");
                }
                self.status = Status::Done {
                    text: format!("Saved to {}", path.display()),
                    link: None,
                };
            }
            Share::YouTube => {
                let session = ctx.youtube.clone();
                let details = VideoDetails {
                    title: self.text.title.clone(),
                    description: self.text.description.clone(),
                    tags: short::tag_list(&self.text.tags),
                    privacy: self.text.privacy,
                    category: if self.source.as_ref().is_some_and(|s| s.game.is_some()) {
                        "20"
                    } else {
                        "22"
                    },
                };
                let file = path.clone();
                self.upload = spawn("estream-short-upload", move |p| {
                    youtube_upload::upload(&session, &file, &details, &|x| p.set(x))
                });
            }
            Share::Other(platform) => {
                if let Err(e) = crate::shell::reveal(&path) {
                    tracing::warn!(error = %e, "showing the short");
                }
                let text = caption(&self.text.title, &short::tag_list(&self.text.tags));
                let copied = crate::shell::copy_text(&text).is_ok();
                if let Err(e) = crate::shell::open_url(platform.upload_url()) {
                    effects.push(Effect::Toast(
                        format!("Couldn't open {}: {e}", platform.label()),
                        true,
                    ));
                }
                self.status = Status::Done {
                    text: format!(
                        "Saved{}: {}.",
                        if copied {
                            ", and the title and tags are copied"
                        } else {
                            ""
                        },
                        platform.hint()
                    ),
                    link: None,
                };
            }
        }
        effects
    }

    pub fn action(&mut self, ctx: &Ctx<'_>, field: &str, index: i32, value: f32) -> Vec<Effect> {
        let i = index.max(0) as usize;
        let v = value as f64;
        if let Some(platform) = Platform::from_action(field) {
            return self.share(ctx, Share::Other(platform));
        }
        match field {
            "template" if i < self.templates.len() && i != self.template => {
                self.template = i;
                self.refill();
                self.rebuild(ctx);
                self.refresh_overlay_rows();
            }
            "start" | "end" => {
                let duration = self.source.as_ref().map_or(0.0, |s| s.duration);
                if field == "start" {
                    self.start = v.clamp(0.0, (self.end - 0.5).max(0.0));
                } else {
                    self.end = v.clamp(self.start + 0.5, duration.max(self.start + 0.5));
                }
                self.rebuild(ctx);
                // Show where the clip now starts (after the intro).
                if let (Some(p), Some(at)) = (
                    &self.preview,
                    self.montage.layout().get(self.montage.content().start),
                ) {
                    p.seek(
                        at.start
                            + if field == "end" {
                                at.end - at.start - 0.05
                            } else {
                                0.0
                            },
                    );
                }
            }
            "privacy" => {
                self.text.privacy = Privacy::at(i);
                self.text.edited[3] = true;
            }
            "play" => {
                if let Some(p) = &self.preview {
                    p.toggle();
                }
            }
            "seek" => {
                if let Some(p) = &self.preview {
                    p.seek(v);
                }
            }
            "save" => return self.share(ctx, Share::Save),
            "youtube" => return self.share(ctx, Share::YouTube),
            "export-plain" => {
                if let Some(share) = self.last_share {
                    return self.share_as(ctx, share, true);
                }
            }
            "cancel" => {
                if let Some((_, job)) = &self.export {
                    job.progress.cancel();
                }
                if let Some(job) = &self.upload {
                    job.progress.cancel();
                }
            }
            "open-link" | "copy-link" => {
                if let Status::Done {
                    link: Some(link), ..
                } = &self.status
                {
                    let result = if field == "open-link" {
                        crate::shell::open_url(link).map_err(|e| e.to_string())
                    } else {
                        crate::shell::copy_text(link)
                    };
                    match result {
                        Ok(()) if field == "copy-link" => {
                            return vec![Effect::Toast("Link copied".into(), false)];
                        }
                        Ok(()) => {}
                        Err(e) => return vec![Effect::Toast(e, true)],
                    }
                }
            }
            "studio" => {
                if let Some(path) = &self.exported {
                    let _ = crate::shell::reveal(path);
                }
                if let Err(e) = crate::shell::open_url(youtube_upload::STUDIO_UPLOAD) {
                    return vec![Effect::Toast(
                        format!("Couldn't open YouTube Studio: {e}"),
                        true,
                    )];
                }
            }
            "connect" => return vec![Effect::ConnectYouTube],
            "reveal" => {
                if let Some(path) = &self.exported {
                    let _ = crate::shell::reveal(path);
                }
            }
            "open-editor" => {
                return match self.save_montage(ctx) {
                    Ok(path) => {
                        let montage = self.montage.clone();
                        self.close();
                        vec![Effect::OpenEditor(path, Box::new(montage))]
                    }
                    Err(e) => vec![Effect::Toast(format!("Couldn't save the short: {e}"), true)],
                };
            }
            // Templates.
            "tpl-edit" => self.editing = !self.editing,
            "tpl-new" => {
                let base = self.current().cloned().unwrap_or_default();
                let id = short::next_id(&self.templates);
                let mut name = format!("{} copy", base.name);
                let mut n = 2;
                while self.templates.iter().any(|t| t.name == name) {
                    name = format!("{} copy {n}", base.name);
                    n += 1;
                }
                self.templates.push(ShortTemplate { id, name, ..base });
                self.template = self.templates.len() - 1;
                self.editing = true;
                return self.templates_changed(ctx);
            }
            "tpl-delete" if self.templates.len() > 1 => {
                let gone = self.templates.remove(self.template);
                self.template = self.template.min(self.templates.len() - 1);
                if gone.id == self.default {
                    self.default = self.templates[0].id;
                }
                return self.templates_changed(ctx);
            }
            "tpl-default" => {
                if let Some(t) = self.current() {
                    self.default = t.id;
                    return vec![Effect::SaveTemplates(self.templates.clone(), self.default)];
                }
            }
            "tpl-shape" | "tpl-size" | "tpl-fps" => {
                return self.edit_template(ctx, |t| {
                    let (mut shape, mut size, mut fps) = (
                        crate::montage::index_of(t.format) as usize,
                        crate::montage::size_index(t.format),
                        crate::montage::fps_index(t.format),
                    );
                    match field {
                        "tpl-shape" => shape = i,
                        "tpl-size" => size = i,
                        _ => fps = i,
                    }
                    t.format = crate::montage::format_of(shape, size, fps);
                });
            }
            "tpl-framing" => return self.edit_template(ctx, |t| t.framing = framing_at(i)),
            "tpl-fade" => return self.edit_template(ctx, |t| t.fade_out = value.clamp(0.0, 5.0)),
            "tpl-privacy" => return self.edit_template(ctx, |t| t.privacy = Privacy::at(i)),
            "tpl-pick-intro" | "tpl-pick-outro" => {
                let outro = field == "tpl-pick-outro";
                let title = if outro {
                    "Choose the outro video"
                } else {
                    "Choose the intro video"
                };
                if let Some(path) = crate::montage::pick_video(title) {
                    return self.edit_template(ctx, |t| {
                        if outro {
                            t.outro = Some(path);
                        } else {
                            t.intro = Some(path);
                        }
                    });
                }
            }
            "tpl-clear-intro" => return self.edit_template(ctx, |t| t.intro = None),
            "tpl-clear-outro" => return self.edit_template(ctx, |t| t.outro = None),
            _ if field.starts_with("overlay") => {
                return self.overlay_action(ctx, field, i, value);
            }
            _ => {}
        }
        Vec::new()
    }

    pub fn text(&mut self, ctx: &Ctx<'_>, field: &str, text: &str) -> Vec<Effect> {
        match field {
            "title" => {
                self.text.title = text.to_owned();
                self.text.edited[0] = true;
                // The montage (and its file) is named after the title.
                self.montage.name = text.trim().to_owned();
            }
            "description" => {
                self.text.description = text.to_owned();
                self.text.edited[1] = true;
            }
            "tags" => {
                self.text.tags = text.to_owned();
                self.text.edited[2] = true;
            }
            "tpl-name" if !text.trim().is_empty() => {
                let name = text.trim().to_owned();
                return self.edit_template(ctx, |t| t.name = name);
            }
            "tpl-title" => {
                let s = text.to_owned();
                return self.edit_template(ctx, |t| t.title = s);
            }
            "tpl-description" => {
                let s = text.to_owned();
                return self.edit_template(ctx, |t| t.description = s);
            }
            "tpl-tags" => {
                let s = text.to_owned();
                return self.edit_template(ctx, |t| t.tags = s);
            }
            _ => {
                if let Some(key) = field.strip_prefix("overlay-text:") {
                    return self.overlay_text(ctx, key, text);
                }
            }
        }
        Vec::new()
    }

    /// Picks up preview frames and finished work. Returns whether the form should refresh.
    pub fn tick(&mut self, ctx: &Ctx<'_>) -> (bool, Vec<Effect>) {
        let mut changed = false;
        let mut effects = Vec::new();
        if let Some(p) = &self.preview {
            if let Some(frame) = p.latest()
                && frame.sequence != self.preview_sequence
            {
                self.preview_sequence = frame.sequence;
                self.preview_image = Image::try_from(frame.texture).ok();
                changed = true;
            }
            if p.is_playing() {
                changed = true;
            }
        }
        if let Some((share, job)) = &self.export {
            changed = true;
            let share = *share;
            match job.done.try_recv() {
                Ok(Ok(path)) => {
                    self.export = None;
                    self.exported = Some(path.clone());
                    self.stale = self.plain;
                    if self.is_open() {
                        effects.extend(self.exported(ctx, share, path));
                    } else {
                        effects.push(Effect::Toast(
                            format!("Short saved to {}", path.display()),
                            false,
                        ));
                    }
                }
                Ok(Err((err, overlay))) => {
                    self.export = None;
                    if !err.contains("cancelled") {
                        self.status = Status::Failed {
                            text: format!("Couldn't export the short: {err}"),
                            studio: false,
                            connect: false,
                            plain: overlay,
                        };
                    }
                }
                Err(TryRecvError::Disconnected) => self.export = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(job) = &self.upload {
            changed = true;
            match job.done.try_recv() {
                Ok(Ok(id)) => {
                    self.upload = None;
                    let link = youtube_upload::video_url(&id);
                    if !self.is_open() {
                        effects.push(Effect::Toast(format!("Short uploaded: {link}"), false));
                    }
                    self.status = Status::Done {
                        text: "Uploaded to YouTube".into(),
                        link: Some(link),
                    };
                }
                Ok(Err(err)) => {
                    self.upload = None;
                    if err == UploadError::QuotaUsedUp {
                        crate::youtube_quota::used_up();
                    }
                    if !self.is_open() && err != UploadError::Cancelled {
                        effects.push(Effect::Toast(err.message(), true));
                    }
                    self.status = Status::Failed {
                        text: err.message(),
                        studio: err.offer_studio(),
                        connect: matches!(err, UploadError::SignedOut | UploadError::NotConnected),
                        plain: false,
                    };
                }
                Err(TryRecvError::Disconnected) => self.upload = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        (changed && self.is_open(), effects)
    }

    pub fn form(&self, ctx: &Ctx<'_>) -> ShortForm {
        let mut form = ShortForm::default();
        let Some(source) = &self.source else {
            return form;
        };
        let t = self.current().cloned().unwrap_or_default();
        form.clip_name = source.title.clone().into();
        form.templates = ModelRc::new(VecModel::from(
            self.templates
                .iter()
                .map(|t| {
                    if t.id == self.default {
                        SharedString::from(format!("{} (default)", t.name))
                    } else {
                        SharedString::from(t.name.as_str())
                    }
                })
                .collect::<Vec<_>>(),
        ));
        form.template = self.template as i32;
        form.is_default = t.id == self.default;
        form.can_delete = self.templates.len() > 1;
        form.duration = source.duration as f32;
        form.start = self.start as f32;
        form.end = self.end as f32;
        form.aspect = t.format.aspect() as f32;
        form.look = look_of(&t).into();
        let total = self.montage.duration();
        form.total = total as f32;
        form.summary = format!(
            "{} long · the clip from {} to {}",
            crate::clips::format_length(total.floor()),
            crate::clips::format_length(self.start.floor()),
            crate::clips::format_length(self.end.floor())
        )
        .into();
        if let Some(p) = &self.preview {
            form.playing = p.is_playing();
            form.position = p.position() as f32;
        }
        if let Some(image) = &self.preview_image {
            form.preview = image.clone();
            form.has_preview = true;
        }
        form.title = self.text.title.clone().into();
        form.description = self.text.description.clone().into();
        form.tags = self.text.tags.clone().into();
        form.privacy = self.text.privacy.index() as i32;
        form.youtube_connected = ctx.youtube.account().is_some();
        if let Some((share, job)) = &self.export {
            form.busy = true;
            form.progress = job.progress.get();
            form.busy_text = match share {
                Share::Save => "Saving".into(),
                Share::YouTube => "Getting it ready for YouTube".into(),
                Share::Other(p) => format!("Getting it ready for {}", p.label()).into(),
            };
        } else if let Some(job) = &self.upload {
            form.busy = true;
            form.progress = job.progress.get();
            form.busy_text = "Uploading to YouTube".into();
        }
        match &self.status {
            Status::Idle => {}
            Status::Done { text, link } => {
                form.status = text.clone().into();
                form.link = link.clone().unwrap_or_default().into();
            }
            Status::Failed {
                text,
                studio,
                connect,
                plain,
            } => {
                form.status = text.clone().into();
                form.status_error = true;
                form.offer_studio = *studio;
                form.offer_connect = *connect;
                form.offer_plain = *plain;
            }
        }
        form.has_file = self.exported.as_ref().is_some_and(|p| p.is_file());
        // The template editor.
        form.editing = self.editing;
        form.tpl_name = t.name.clone().into();
        form.tpl_shape = crate::montage::index_of(t.format);
        form.tpl_size = crate::montage::size_index(t.format) as i32;
        form.tpl_fps = crate::montage::fps_index(t.format) as i32;
        form.tpl_framing = framing_index(t.framing) as i32;
        form.tpl_intro = t.intro.as_deref().map(file_name).unwrap_or_default().into();
        form.tpl_outro = t.outro.as_deref().map(file_name).unwrap_or_default().into();
        form.tpl_fade = t.fade_out;
        form.tpl_title = t.title.clone().into();
        form.tpl_description = t.description.clone().into();
        form.tpl_tags = t.tags.clone().into();
        form.tpl_privacy = t.privacy.index() as i32;
        self.overlay_form(&t, &mut form);
        form
    }
}

impl ShortUi {
    fn overlay_form(&self, t: &ShortTemplate, form: &mut ShortForm) {
        let mut names: Vec<SharedString> = vec!["None".into()];
        names.extend(
            short_overlay::SHIPPED
                .iter()
                .map(|(_, n)| SharedString::from(*n)),
        );
        names.push("Choose a page…".into());
        if let Some(o) = &t.overlay {
            let shipped = short_overlay::shipped_index(&o.page);
            form.overlay = match shipped {
                Some(i) => i as i32 + 1,
                None => {
                    names.push(short_overlay::name_of(&o.page).into());
                    names.len() as i32 - 1
                }
            };
            form.overlay_shipped = shipped.is_some();
            form.overlay_span = (o.span == Span::Whole) as i32;
            form.overlay_props = ModelRc::from(self.overlay_rows.clone());
            form.overlay_error = self
                .preview
                .as_ref()
                .and_then(Preview::error)
                .unwrap_or_default()
                .into();
        }
        form.overlays = ModelRc::new(VecModel::from(names));
        if form.busy && self.export.is_some() && crate::export_pace::is_live() {
            form.busy_text = format!("{} (slower while you're live)", form.busy_text).into();
        }
    }
}

/// The short's montage, for tests and the editor.
#[cfg(test)]
impl ShortUi {
    fn montage(&self) -> &Montage {
        &self.montage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caption_is_the_title_then_hashtags() {
        assert_eq!(
            caption("Clutch ace #shorts", &["gaming".into(), "big play".into()]),
            "Clutch ace #shorts\n\n#gaming #bigplay"
        );
        assert_eq!(caption("Ace", &[]), "Ace");
        assert_eq!(caption(" ", &["x".into()]), "#x");
    }

    fn source() -> Source {
        Source {
            path: PathBuf::from("clip.mkv"),
            title: "Clutch ace".into(),
            game: Some("Bodycam".into()),
            created: chrono::Local::now(),
            duration: 60.0,
            events: vec![20.0],
            start: 12.0,
            end: 40.0,
        }
    }

    /// Text and montage logic without a GPU: what `open` does, minus the preview.
    fn opened(templates: Vec<ShortTemplate>) -> ShortUi {
        let mut ui = ShortUi {
            templates,
            source: Some(source()),
            start: 12.0,
            end: 40.0,
            ..ShortUi::default()
        };
        ui.refill();
        ui
    }

    #[test]
    fn a_new_overlay_is_shown_where_it_has_come_in() {
        use estream_montage::model::{Format, Segment};
        let mut m = Montage::new("t", Format::VERTICAL);
        m.segments.push(Segment::new(1, "clip.mkv", 0.0, 10.0));
        assert_eq!(overlay_shows_at(&m, 0.0), None, "no overlay");
        m.overlay = Some(Overlay::default());
        assert_eq!(overlay_shows_at(&m, 0.0), Some(1.5));
        assert_eq!(overlay_shows_at(&m, 4.0), None, "already showing");
        m.segments[0] = Segment::new(1, "clip.mkv", 0.0, 2.0);
        assert_eq!(overlay_shows_at(&m, 0.0), Some(1.0), "a short clip");
    }

    #[test]
    fn the_text_starts_from_the_template_and_typed_text_stays() {
        let a = ShortTemplate {
            description: "From {game}".into(),
            tags: "shorts".into(),
            ..ShortTemplate::default()
        };
        let b = ShortTemplate {
            id: 2,
            title: "{game}: {title}".into(),
            description: "Other".into(),
            tags: "b".into(),
            privacy: Privacy::Public,
            ..ShortTemplate::default()
        };
        let mut ui = opened(vec![a, b]);
        assert_eq!(ui.text.title, "Clutch ace #shorts");
        assert_eq!(ui.text.description, "From Bodycam");
        // The user types a description, then picks the other template.
        ui.text.description = "Mine".into();
        ui.text.edited[1] = true;
        ui.template = 1;
        ui.refill();
        assert_eq!(ui.text.title, "Bodycam: Clutch ace");
        assert_eq!(ui.text.description, "Mine");
        assert_eq!(ui.text.tags, "b");
        assert_eq!(ui.text.privacy, Privacy::Public);
        assert!(ui.montage().segments.is_empty());
    }

    #[test]
    fn platforms_have_upload_pages() {
        for a in ["tiktok", "instagram", "facebook"] {
            let p = Platform::from_action(a).unwrap();
            assert!(p.upload_url().starts_with("https://"));
        }
        assert_eq!(Platform::from_action("save"), None);
    }
}
