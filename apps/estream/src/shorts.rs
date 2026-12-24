//! Make a short (the `add-quick-shorts` change): one part of one clip between a template's intro
//! and outro, previewed, then saved, uploaded to YouTube or handed to another platform's upload
//! page. A short is a montage: it's saved with the montages and opens in the montage editor.
//!
//! Export and upload run on their own threads; [`ShortUi::tick`] picks up the results.

use crate::montage::{Job, duration_of, file_name, framing_at, framing_index, spawn, unique};
use crate::ui::ShortForm;
use crate::youtube_upload::{self, UploadError, VideoDetails};
use estream_gpu::GpuContext;
use estream_montage::Montage;
use estream_montage::export::{ExportOptions, ExportPreset};
use estream_montage::preview::Preview;
use estream_montage::short::{self, Privacy, ShortSource, ShortTemplate};
use slint::{Image, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::path::PathBuf;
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
    export: Option<(Share, Job<Result<PathBuf, String>>)>,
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
    ) {
        self.close();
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
                self.preview = Some(Preview::start(ctx.gpu, montage));
                self.preview_sequence = 0;
            }
        }
    }

    /// A template changed (edited, added, removed or made the default): save the list.
    fn templates_changed(&mut self, ctx: &Ctx<'_>) -> Vec<Effect> {
        self.refill();
        self.rebuild(ctx);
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

    /// Exports the short (unless the last export is still current), then shares it.
    fn share(&mut self, ctx: &Ctx<'_>, share: Share) -> Vec<Effect> {
        if self.busy() || self.source.is_none() {
            return Vec::new();
        }
        if share == Share::YouTube && ctx.youtube.account().is_none() {
            self.status = Status::Failed {
                text: UploadError::NotConnected.message(),
                studio: false,
                connect: true,
            };
            return Vec::new();
        }
        self.status = Status::Idle;
        if let Err(e) = self.save_montage(ctx) {
            return vec![Effect::Toast(format!("Couldn't save the short: {e}"), true)];
        }
        if !self.stale
            && let Some(path) = self.exported.clone().filter(|p| p.is_file())
        {
            return self.exported(ctx, share, path);
        }
        if let Some(p) = &self.preview {
            p.pause();
        }
        let montage = self.montage.clone();
        let path = unique(&ctx.montages, &montage.name, "mp4");
        let options = ExportOptions {
            preset: ExportPreset::Source,
            ..ExportOptions::new(&path)
        };
        let gpu = ctx.gpu.clone();
        self.export = spawn("estream-short-export", move |p| {
            estream_montage::export::export(&gpu, &montage, &options, &mut |x| p.set(x))
                .map_err(|e| e.to_string())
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
            _ => {}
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
                    self.stale = false;
                    if self.is_open() {
                        effects.extend(self.exported(ctx, share, path));
                    } else {
                        effects.push(Effect::Toast(
                            format!("Short saved to {}", path.display()),
                            false,
                        ));
                    }
                }
                Ok(Err(err)) => {
                    self.export = None;
                    if !err.contains("cancelled") {
                        self.status = Status::Failed {
                            text: format!("Couldn't export the short: {err}"),
                            studio: false,
                            connect: false,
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
            } => {
                form.status = text.clone().into();
                form.status_error = true;
                form.offer_studio = *studio;
                form.offer_connect = *connect;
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
        form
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
