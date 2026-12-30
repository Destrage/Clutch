//! The studio controller: owns the engine, turns UI callbacks into engine
//! commands, and turns engine snapshots/events back into UI models.

use crate::actions::{self, Action, Key};
use crate::interact::{self, Corner, Drag, DragKind, Handle, ItemGeom, Modifiers};
use crate::presets::{self, PRESETS};
use crate::settings::{
    GameAudio, InspectorState, PanelLayout, Paths, Settings, ThemeMode, WindowState,
};
use crate::ui::{
    AppWindow, AudioInspect, CanvasBox, CanvasForm, CanvasSize, CanvasTab, ColorPicking,
    DestCanvas, DestinationRow, FilterParamRow, FilterRow, GradientStopRow, Guide, Inspect,
    InspectorFolds, LayerRow, LiveRow, Matching, MediaInspect, MixerStrip, ObsImportForm,
    PaletteEntry, Platform, Preset, PropRow, SceneRow, SettingsForm, SetupLine, SourceType,
    TemplateCard, TemplateForm, Theme, VarFill, VarHint, VarHints, VarRow, VideoFilterRow,
};
use estream_core::{BlendMode, BoundsMode, CanvasId, ItemId, Rational, Rgba8, SceneId, SourceId};
use estream_engine::{
    Command, Engine, EngineConfig, Event, ItemPatch, PropKind, SourceInfo, SourceStatus,
    Subscription,
};
use estream_gpu::GpuContext;
use estream_media::Service;
use estream_project::{
    AudioConfig, AudioFilterDef, ItemContent, ItemFill, Monitoring, Project, Scene, SceneItem,
    SourceDef, persist,
};
use glam::Vec2;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod characters_ui;
mod details_thumbnail;
mod mask_ui;
mod mcp_library;
mod mcp_output;
mod motion_ui;
mod shared_macros;
mod shared_variables;
mod soundboard_ui;
mod source_rec_ui;

pub type Shared = Rc<RefCell<App>>;

/// The platforms a Stream event trigger can be limited to, after "Any platform".
const STREAM_PLATFORMS: [&str; 4] = ["youtube", "twitch", "kick", "rumble"];
const BLEND_MODES: [BlendMode; 4] = BlendMode::ALL;
const SIZE_MODES: [BoundsMode; 4] = [
    BoundsMode::None,
    BoundsMode::Stretch,
    BoundsMode::Fit,
    BoundsMode::Fill,
];

pub struct App {
    window: slint::Weak<AppWindow>,
    paths: Paths,
    pub settings: Settings,
    /// The UI's GPU device (Slint draws with it; clips and montages render on it).
    gpu: GpuContext,
    /// The studio engine's device: its own on Windows, else the UI's.
    engine_gpu: GpuContext,
    engine: Option<Engine>,
    subscription: Option<Subscription>,
    collection: PathBuf,
    /// The setup to return to when "New setup" is cancelled.
    previous_setup: Option<PathBuf>,

    scenes_model: Rc<VecModel<SceneRow>>,
    layers_model: Rc<VecModel<LayerRow>>,
    guides_model: Rc<VecModel<Guide>>,
    palette_model: Rc<VecModel<PaletteEntry>>,
    /// The music source's track list, kept between refreshes: replacing it on every refresh
    /// would rebuild the rows under the pointer and swallow clicks.
    music_tracks: Rc<VecModel<SharedString>>,
    props_model: Rc<VecModel<PropRow>>,
    /// The selected source's video and audio filters, updated in place so their sliders keep
    /// working while dragged (see [`sync_filter_model`]).
    video_filters_model: Rc<VecModel<VideoFilterRow>>,
    audio_filters_model: Rc<VecModel<FilterRow>>,
    /// Cache key and schema behind the current property rows.
    props: Option<((SourceId, String, u64), estream_engine::PropertySchema)>,
    props_generation: u64,
    /// The selected color of a gradient being edited in the inspector.
    gradient_stop: usize,
    /// The selected color of the selected item's gradient fill.
    fill_stop: usize,
    /// What the color picker is editing (while it is open).
    picker: Option<Picker>,
    /// The eyedropper is picking (until a click, Esc or a right click).
    eyedropper: Option<Eyedropper>,
    /// Canvas settings: the background being edited, and its selected gradient color.
    canvas_bg: estream_core::Paint,
    canvas_bg_stop: usize,

    geoms: Vec<ItemGeom>,
    selection: Option<ItemId>,
    /// A source picked in the mixer that has no item in the active scene.
    selected_source: Option<SourceId>,
    mixer_model: Rc<VecModel<MixerStrip>>,
    /// The destinations panel's rows, updated in place: replacing them every refresh rebuilt
    /// the Start buttons, and a click whose press and release straddled that was lost.
    live_model: Rc<VecModel<LiveRow>>,
    live_active_model: Rc<VecModel<LiveRow>>,
    /// The Variables panel's rows, and edits waiting for Apply (as typed or picked).
    var_model: Rc<VecModel<VarRow>>,
    var_pending: std::collections::BTreeMap<estream_core::VariableId, serde_json::Value>,
    /// The Studio Variables panel lists every variable, not only the selected scene's.
    var_all: bool,
    /// Variables added in the panel while it lists one scene's: kept in view though nothing
    /// uses them yet.
    var_kept: std::collections::HashSet<String>,
    /// Browser sources: on air or not, and their frame rate cap off air.
    page_air: HashMap<SourceId, PageAir>,
    /// Countdowns whose end has fired "Countdown ends" (variable, end).
    countdowns_done: std::collections::HashSet<(estream_core::VariableId, i64)>,
    /// Sound analysis for pages that ask for it: (source or canvas mix, canvas, bands).
    page_audio: HashMap<SourceId, (PageAudioKey, crate::overlay::audio::Analysis)>,
    meter_holds: HashMap<SourceId, [(f32, Instant); 2]>,
    /// Sources whose peak reached 0 dB since their CLIP marker was cleared.
    clipped: std::collections::HashSet<SourceId>,
    mixer_at: Instant,
    /// Programs Desktop Audio carries twice (left out, also carried), checked once a second.
    audio_doubles: Option<(String, Vec<String>)>,
    audio_doubles_at: Instant,
    hover: Option<ItemId>,
    drag: Option<Drag>,
    /// The mask editor over the preview (while editing a mask).
    mask_edit: Option<crate::mask_edit::Editor>,
    mask_dim: Option<mask_ui::MaskDim>,
    /// Interactive browser sources: the page the left button went down on (and its item),
    /// the page under the pointer, and the page that has the keyboard.
    web_press: Option<(ItemId, String)>,
    web_hover: Option<String>,
    web_focus: Option<String>,
    shut_down: bool,
    clipboard: Option<SceneItem>,
    dirty: bool,

    last_sequence: u64,
    last_infos: Option<Arc<HashMap<SourceId, SourceInfo>>>,
    stats_at: Instant,
    stats_rendered: u64,
    toast_until: Option<Instant>,
    theme_checked_at: Instant,
    recording: Option<estream_media::Recording>,
    replay: Option<estream_media::ReplayBuffer>,
    stream: Option<estream_media::MultiStream>,
    /// Per live destination (same order as `MultiStream::destinations`): its settings index,
    /// last bitrate sample (time, bytes, kbps) and whether its error was already shown.
    stream_dests: Vec<LiveDest>,
    /// The first step of ending the stream from inside the app.
    end_arm: crate::confirm::StopArm,
    record_arm: crate::confirm::StopArm,
    /// The microphones in the edited canvas's mix (for the deck's microphone pill).
    mics: Vec<SourceId>,
    /// Where the action being run came from (decides how a stop is confirmed).
    origin: crate::confirm::Origin,
    /// Destination being edited in Settings.
    dest_selected: Option<usize>,
    /// Studio mode: edit the Preview scene off-air, program shown beside it.
    studio: bool,
    preview_scene: Option<SceneId>,
    last_preview_sequence: u64,
    /// The last picture of each scene (a GPU copy, refreshed twice a second).
    scene_thumbs: HashMap<SceneId, (estream_gpu::wgpu::Texture, slint::Image)>,
    thumb_at: Instant,
    /// How much of the window can be seen, re-checked a few times a second; sets how often
    /// it redraws (each new picture or meter value redraws the whole window).
    visibility: Visibility,
    visibility_at: Instant,
    /// When a canvas picture was last handed to the window.
    picture_at: Instant,
    /// The textures the main view and the studio Program view show; each new canvas
    /// picture is copied into them (see `show_picture`).
    main_picture: Option<ShownPicture>,
    program_picture: Option<ShownPicture>,
    /// Studio mode when the pictures were handed to the views.
    pictures_studio: bool,
    /// When the live scene card last got a new picture, and its pictures on the UI's device
    /// (a new image each time, unlike the views).
    card_at: Instant,
    card_picture: estream_engine::UiPreview,
    /// What the shader editor is editing.
    shader_target: ShaderTarget,
    /// Canvas shown and edited in the studio (`None` = the first).
    current_canvas: Option<CanvasId>,
    /// Last file written by a recording or replay save, for "Show in folder".
    last_output: Option<std::path::PathBuf>,
    /// Last replay saved (reported to remote clients).
    last_replay: Option<std::path::PathBuf>,
    /// Last finished recording (reported to remote clients).
    last_recording: Option<std::path::PathBuf>,
    /// The remote control server, when enabled and running.
    api: Option<estream_api::Api>,
    /// Why the remote control server isn't running (port in use, …), or "".
    api_error: String,
    /// Restart the server at this time (debounces typing in the port and password fields).
    remote_restart_at: Option<Instant>,
    /// The AI assistant (MCP) endpoint while it is on.
    mcp: Option<estream_api::Mcp>,
    /// Why the MCP endpoint didn't start ("" = it did, or it's off).
    mcp_error: String,
    /// Restart the MCP endpoint at this time (after a port change settles).
    mcp_restart_at: Option<Instant>,
    /// The virtual camera, while on.
    vcam: Option<estream_media::vcam::VirtualCamOutput>,
    /// A running install of the camera component: its result, and whether to start after.
    vcam_install: Option<(std::sync::mpsc::Receiver<Result<(), String>>, bool)>,
    /// Last camera failure shown (not repeated every tick).
    vcam_error_shown: bool,
    /// Devices found for the first-run wizard.
    wizard_detected: Option<presets::Detected>,
    /// What the user ticked or unticked in the wizard.
    wizard_choices: presets::Choices,
    /// Macros and triggers (taken out while it calls back into the app).
    runner: Option<estream_automation::Runner>,
    /// Macro open in the Automation dialog.
    auto_selected: Option<estream_core::MacroId>,
    /// The editor row whose branch Add step adds to (an If or Otherwise row); none: the end.
    step_target: Option<usize>,
    /// The If row whose Remove was clicked once (a second click removes it with its steps).
    step_armed: Option<usize>,
    /// Trigger whose hotkey is being recorded.
    auto_recording: Option<usize>,
    /// The soundboard: decoded sounds and what is playing.
    board: crate::soundboard::Runtime,
    /// The soundboard panel and editor.
    board_ui: soundboard_ui::BoardUi,
    /// Macros shared by every setup, as last read or written.
    macros_shared: shared_macros::SharedMacrosState,
    vars_shared: shared_variables::SharedVariablesState,
    /// The Automation dialog's lists, kept across refreshes (see [`AutoModels`]).
    auto_models: AutoModels,
    /// The settings form's lists, kept across refreshes (see [`FormModels`]).
    form_models: FormModels,
    /// Interface zoom: what was applied and the monitor it was fitted to.
    zoom: crate::zoom::ZoomState,
    /// The guided tour while it is on screen.
    tour: Option<crate::tour::State>,
    /// The Mask panel's shape rows (kept like [`FormModels`], for the same reason).
    mask_shapes: Rc<VecModel<crate::ui::MaskShapeRow>>,
    /// Stats history and health alerts.
    monitor: estream_health::Monitor,
    system: estream_health::SystemSampler,
    health_at: Instant,
    /// Clip mode, the clip hotkey, auto-clip and the clip library.
    clipper: crate::clips::Clipper,
    /// The recordings in the recording folder (shown in the Clips view).
    recordings: estream_clips::Library,
    /// Markers for the recording in progress: its file, when it started, the markers so far.
    markers: Option<(PathBuf, Instant, estream_clips::markers::Markers)>,
    /// Recordings finished this session (file, started, stopped), newest last, so events that
    /// arrive late (from replay files) still get a marker in the recording that covered them.
    finished_recordings: Vec<(PathBuf, Instant, Instant)>,
    /// A fullscreen program offered as a game (exe, window title), until answered.
    clip_ask: Option<(String, String)>,
    /// The Clips view.
    clips_ui: crate::clips::ClipsUi,
    /// A clip is in fullscreen: the window as it was before, and whether it was already
    /// fullscreen.
    clip_fullscreen: Option<(WindowState, bool)>,
    /// The chat tabs and their pages.
    chat: crate::chat::ChatUi,
    /// The destinations the chat tabs were made from (rebuilt when they change).
    chat_sources: Vec<(String, estream_media::Service, String)>,
    /// The selected chat page has shown a frame.
    chat_has_frame: bool,
    /// Who is in the selected tab's chat, as last shown.
    chat_people: Option<crate::viewers::Chatters>,
    /// The platform page shown in the chat panel (None: the combined chat).
    chat_page: Option<usize>,
    /// The combined chat: its readers, the rows shown, how many messages were taken from the
    /// feed, and where replies can go (None: every platform).
    livechat: crate::livechat::LiveChat,
    chat_lines: Rc<VecModel<crate::ui::ChatLine>>,
    /// Emote images and the layout of chat lines with emotes (one entry per `chat_lines` row).
    chat_emotes: crate::emotes::ChatEmotes,
    chat_seen: u64,
    /// Chat messages since the stream started (`None` while off air), for assistants.
    chat_count: Option<u64>,
    /// Plays stream event sounds on the monitoring device (started on first use).
    event_sounds: Option<estream_media::sounds::SoundPlayer>,
    /// When a sound about a problem while live is due.
    live_sounds: crate::live_sounds::LiveSounds,
    /// Event sound files found missing (reported once each).
    missing_sounds: std::collections::HashSet<PathBuf>,
    /// Serves the overlay pages (Alerts, Chat overlay) to browser sources on this PC.
    overlay: Option<crate::overlay::OverlayServer>,
    /// The Test button counts last seen per Alerts source.
    alert_tests: HashMap<SourceId, Vec<i64>>,
    /// Push to talk keys, watched for every source that has one.
    talk_keys: crate::talk_keys::TalkKeys,
    talk_watched: Vec<(SourceId, String)>,
    /// Each Chat overlay's Test presses seen so far.
    chat_tests: HashMap<SourceId, i64>,
    /// The Chat overlay sources (id, settings), for routing chat lines to their pages.
    chat_overlays: Vec<(String, serde_json::Value)>,
    /// Whether any overlay source exists (the chat is then read even with its panel closed).
    has_overlays: bool,
    overlay_synced: Instant,
    chat_shown: Option<(
        Vec<crate::ui::ChatStateRow>,
        Vec<Option<crate::livechat::Platform>>,
        bool,
    )>,
    chat_reply_to: Vec<Option<crate::livechat::Platform>>,
    /// A reply being sent: the platforms that couldn't send it arrive here.
    chat_sending: Option<std::sync::mpsc::Receiver<Vec<String>>>,
    /// The connected Kick account (replying to Kick chat), and a sign-in in progress.
    kick: crate::kick::Session,
    kick_connect: Option<crate::kick::Connecting>,
    /// The connected Rumble channel, the link being typed, and a check of it in progress.
    rumble: crate::rumble::Session,
    rumble_link: String,
    rumble_connect: Option<std::sync::mpsc::Receiver<Result<crate::rumble::RumbleAccount, String>>>,
    /// When sending to Rumble started, and whether a stream it doesn't show was reported.
    rumble_sending: Option<(Instant, bool)>,
    /// Filling a destination's stream key from its account: the destination and the result.
    stream_fill: Vec<(usize, std::sync::mpsc::Receiver<StreamFill>)>,
    /// The destination whose key the Go Live box is waiting for after "Sign in".
    golive_signin: Option<usize>,
    /// The Go live window asked for this destination's key (settings index) to try section
    /// (index) again once it arrives.
    details_key_wait: Option<(usize, usize)>,
    /// "Go live anyway?" is open: the start it holds back.
    pending_start: Option<PendingStart>,
    /// Turning an avatar off on air, waiting for the answer.
    pending_uncover: Option<crate::avatar::Pending>,
    /// Sources recorded to files of their own.
    source_recs: source_rec_ui::SourceRecs,
    /// The "My characters" window while it is open.
    characters: Option<characters_ui::Characters>,
    /// Sources known to show an avatar's camera without one (each is announced once).
    bare_twins: Vec<(String, String)>,
    /// The Alerts inspector's "Open Settings → Stream" was pressed.
    open_accounts: bool,
    /// What YouTube does with the stream, while streaming to YouTube with it connected.
    yt_watch: Option<YouTubeWatch>,
    /// The YouTube broadcast Clutch created for this stream while it isn't live yet: its id and
    /// when it was made. Deleted when the stream ends before it goes live.
    yt_created: Option<(String, Instant)>,
    /// Setting up the stream details before going live (the Go live window, or the same work
    /// without it).
    details: Option<crate::golive::Window>,
    /// AI assistants reading or setting stream details (windows that aren't shown).
    mcp_details: Vec<mcp_output::DetailsJob>,
    /// A canvas picture being saved as a YouTube thumbnail in the Go live window.
    details_thumbnail_job: Option<details_thumbnail::ThumbnailJob>,
    /// The chosen thumbnail's picture, read once.
    thumbnail_picture: Option<(PathBuf, slint::Image)>,
    /// The set of details the Go live window works with ("" the open setup's chosen one).
    details_set_name: String,
    /// The Go live window's sections, updated in place: a new model on every search result
    /// would rebuild the category field under the cursor and take its focus.
    details_model: Rc<VecModel<crate::ui::DetailsSection>>,
    details_keys: Rc<VecModel<crate::ui::DetailsKey>>,
    /// Sharing: the YouTube watch link per destination (from the Go live window), the links the
    /// Share window shows, the go-live announcer, and Discord post results from worker threads.
    share_youtube: HashMap<usize, String>,
    share_links: Vec<crate::share::Link>,
    share_title: String,
    /// When the stream first reached the air (for the announcement), while streaming.
    share_live_since: Option<Instant>,
    announcer: crate::share::Announcer,
    share_tx: std::sync::mpsc::Sender<ShareResult>,
    share_rx: std::sync::mpsc::Receiver<ShareResult>,
    /// `details` is shown as the Go live window.
    details_shown: bool,
    /// `details` was opened by the live panel for these destinations (settings indices): only
    /// they start. Empty: opened by Go Live, every enabled destination starts.
    details_only: Vec<usize>,
    /// Starting a waiting YouTube broadcast.
    yt_start: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// Viewer counts while live.
    viewers: crate::viewers::ViewerCounts,
    /// The channel variables (counts, latest supporters, this stream's totals).
    channel: crate::channel::Channel,
    /// The names text sources' placeholders can use, with their values now (the suggestion
    /// list reads them).
    var_hints: Rc<RefCell<Vec<crate::var_hints::Hint>>>,
    /// The connected Twitch account, shared with the viewer counts (which renew its token).
    twitch: crate::twitch::Session,
    /// A Twitch sign-in in progress, and the code whose page was opened.
    twitch_connect: Option<(crate::twitch::Connecting, String)>,
    /// The sign-in page shown in a dialog, and the dialog's page area size.
    /// The connected YouTube channel, shared with the viewer counts.
    youtube: crate::youtube::Session,
    /// A YouTube sign-in in progress (in the browser).
    youtube_connect: Option<crate::youtube::Connecting>,
    signin: Option<crate::chat::WebDialog>,
    signin_size: (f32, f32),
    /// Settings → Clips: the game whose auto-clip rules are shown.
    clip_rule_game: usize,
    /// Montages: the saved ones, the New montage wizard and the editor.
    montage_ui: crate::montage::MontageUi,
    /// Make a short: the panel over the Clips page.
    short_ui: crate::shorts::ShortUi,
    /// Settings → Performance: what the background probe found (`None` until it finishes),
    /// the profile waiting for confirmation, and the settings from before the last change.
    hardware: Arc<Mutex<Option<crate::performance::Hardware>>>,
    /// A new encoder probe result waiting to be saved in settings.
    encoder_probe: Arc<Mutex<Option<crate::settings::EncoderProbe>>>,
    perf_pending: Option<crate::performance::Profile>,
    /// The encoder speed test, while it runs, and what its end (and the upload test's) leads to.
    speed_test: Option<crate::encoder_probe::Measurement>,
    speed_for: Option<SpeedFor>,
    perf_revert: Option<crate::performance::Covered>,
    /// Basic's optional changes the user ticked, by position in the list.
    perf_ticked: Vec<bool>,
    /// The graphics card setting Clutch started with (a change applies after a restart).
    gpu_card_started: Option<crate::settings::GraphicsCard>,
    /// Import from OBS, while its dialog is open.
    obs_import: Option<ObsImportState>,
    /// The upload speed test in progress, what started it, and the last failure.
    upload_test: Option<(crate::speedtest::Test, UploadFor)>,
    upload_error: Option<String>,
    /// The progress last shown on the Performance page (refreshes only when it moves).
    upload_shown: u32,
    /// Whether Settings has been refreshed since the probe finished.
    hardware_shown: bool,
    /// The profile the toast's button switches to.
    toast_action: Option<ToastAction>,
    /// Updates: the updater's phase and download progress (shared with its thread), the
    /// phase the UI last reacted to, whether the running check was asked for, when the next
    /// scheduled check is, and whether an install was started (so closing doesn't start it
    /// twice).
    update_phase: Arc<Mutex<crate::update::Phase>>,
    update_progress: Arc<crate::update::Progress>,
    update_seen: crate::update::Phase,
    update_manual: bool,
    update_next_check: Instant,
    update_installing: bool,
}

/// A destination's server (when the platform gives one) and stream key, or why not.
type StreamFill = Result<(Option<String>, String), String>;

/// What started an upload speed test, and so what happens with its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UploadFor {
    /// Optimize for this PC: recommend a profile once it is done.
    Optimize,
    /// Test again on the Performance page.
    Retest,
    /// The Go Live box, while a destination is added.
    GoLive,
}

/// What the toast's button does.
#[derive(Clone, Debug, PartialEq)]
enum ToastAction {
    /// Switch to a lighter performance profile.
    Profile(crate::performance::Profile),
    /// Set a destination's (by settings index) video bitrate.
    SetBitrate(usize, u32),
    /// Download the update that was found.
    InstallUpdate,
    /// Start the YouTube broadcast that waits for it (auto-start off).
    StartYouTube(String),
    /// Switch a YouTube destination (by settings index) to the stream its broadcast uses.
    UseYouTubeKey(usize, crate::youtube::StreamSetup),
    /// Open a page (the YouTube broadcast Clutch set up, Rumble's live streams).
    OpenUrl(String),
    /// Go live on a destination (by settings index) again, asking for its key.
    NewKey(usize),
}

/// Import from OBS: what was found, what is chosen, and the report after importing.
struct ObsImportState {
    data: Option<estream_project::import::obs::ObsData>,
    /// Scene collections (name and file): the ones found, then any chosen file.
    collections: Vec<(String, PathBuf)>,
    collection: usize,
    /// 0: no profile; otherwise 1 + its index in `data.profiles`.
    profile: usize,
    key: bool,
    error: String,
    /// After importing: the new setup's name and what happened.
    report: Option<(String, estream_project::import::Report)>,
}

/// A Discord post that finished: the webhook's name, whether it was the go-live announcement,
/// and how it went.
struct ShareResult {
    webhook: String,
    auto: bool,
    result: Result<(), String>,
}

/// Checks what YouTube does with the stream sent with `key`, in the background: every 20 seconds
/// until it's live, then every 2 minutes. Dropping it stops the checks.
struct YouTubeWatch {
    key: String,
    rx: std::sync::mpsc::Receiver<crate::youtube::LiveState>,
    state: Option<crate::youtube::LiveState>,
    /// Whether YouTube has been live with this key (then a key change isn't switched to alone).
    seen_live: bool,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl YouTubeWatch {
    /// `created`: the broadcast Clutch created for this stream that isn't live yet, with when it
    /// was made.
    fn start(
        session: crate::youtube::Session,
        key: String,
        created: Option<(String, Instant)>,
    ) -> Self {
        use std::sync::atomic::Ordering;
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (s, k) = (stop.clone(), key.clone());
        let _ = std::thread::Builder::new()
            .name("estream-youtube-status".into())
            .spawn(move || {
                use crate::youtube::LiveState;
                let mut created = created;
                while !s.load(Ordering::Acquire) {
                    let state = session.live_state(&k);
                    let live = matches!(state, Some(LiveState::Live { .. }));
                    // The broadcast was bound before the video started, so auto-start should
                    // act; if it hasn't by now, start it, until it's live.
                    if state == Some(LiveState::Starting)
                        && let Some((id, at)) = &created
                        && at.elapsed() > Duration::from_secs(15)
                        && let Err(e) = session.start_broadcast(id)
                    {
                        tracing::warn!(error = %e, "couldn't start the new YouTube broadcast");
                    }
                    if live {
                        created = None;
                    }
                    if let Some(state) = state
                        && tx.send(state).is_err()
                    {
                        return;
                    }
                    let wait = if live { 120 } else { 20 };
                    for _ in 0..wait * 5 {
                        if s.load(Ordering::Acquire) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            });
        Self {
            key,
            rx,
            state: None,
            seen_live: false,
            stop,
        }
    }
}

impl Drop for YouTubeWatch {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// What the shader editor dialog applies to.
#[derive(Clone, Debug, PartialEq)]
enum ShaderTarget {
    Transition,
    /// A custom video filter: (source, filter id).
    Filter(SourceId, String),
}

const TRANSITION_SHADER_HELP: &str = "Write fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> in WGSL. Available: from_color(uv), to_color(uv), resolution(), ease(t), over(a, b). Colors are linear and premultiplied.";
const FILTER_SHADER_HELP: &str = "Write fn effect(uv: vec2<f32>) -> vec4<f32> in WGSL. Available: source(uv), size(), time(), param(0u..3u) (the four sliders), to_srgb(c), to_linear(c), luma(c). Colors are linear with straight alpha.";

/// A live destination as the app tracks it.
struct LiveDest {
    /// Index into `settings.destinations`.
    config: usize,
    /// Last bitrate sample: (time, bytes sent, kbps).
    rate: (Instant, u64, f64),
    error_shown: bool,
    started: Instant,
}

impl LiveDest {
    fn new(config: usize) -> Self {
        Self {
            config,
            rate: (Instant::now(), 0, 0.0),
            error_shown: false,
            started: Instant::now(),
        }
    }
}

/// A destination's Stop is ignored this long after its Start (the same button: a double-click).
const STOP_GRACE: Duration = Duration::from_secs(2);
/// The Go Live box tests the upload again when the last test is older than this.
const GOLIVE_TEST_REUSE_SECONDS: u64 = 600;

/// Short transport label for a destination, e.g. "RTMPS" or "SRT".
fn protocol_label(s: &estream_media::StreamSettings, long: bool) -> String {
    use estream_media::{Protocol, VideoCodec};
    match s.protocol() {
        Some(Protocol::Rtmp) => {
            let secure = s.server.trim().to_ascii_lowercase().starts_with("rtmps");
            let base = match (secure, long) {
                (true, true) => "RTMPS (encrypted)",
                (true, false) => "RTMPS",
                (false, _) => "RTMP",
            };
            if long && s.codec != VideoCodec::H264 {
                format!("{base}, Enhanced RTMP")
            } else {
                base.to_owned()
            }
        }
        Some(p) => p.label().to_owned(),
        None => String::new(),
    }
}

/// What a refused stream most likely means on TikTok and Facebook, whose accounts and keys have
/// rules of their own (`None`: `error` says enough).
fn refused_reason(service: Service, error: &str) -> Option<&'static str> {
    use estream_media::failure::Failure;
    let closed = [Failure::Refused, Failure::ClosedEarly]
        .iter()
        .any(|f| error.contains(f.message()));
    match service {
        _ if !closed => None,
        Service::TikTok => Some(
            "TikTok refused the stream. The key may be from an earlier LIVE: copy a new server and key",
        ),
        Service::Facebook => Some(
            "Facebook refused the stream. Copy the key again, and check that the account may go live",
        ),
        _ => None,
    }
}

/// Filters added by a voice preset have ids starting with this.
const VOICE_ID: &str = "voice:";
/// How many tracks of a music source's playlist the inspector lists, and how many of them
/// were already played.
const MUSIC_LIST: usize = 15;
const MUSIC_PLAYED: usize = 3;

/// Which voice preset a filter chain uses: 0 for none, else its place in the menu.
fn voice_preset_index(filters: &[AudioFilterDef]) -> i32 {
    use estream_engine::audio_engine::voice::PRESETS;
    filters
        .iter()
        .find(|f| f.id.starts_with(VOICE_ID))
        .and_then(|f| f.settings.get("preset")?.as_str())
        .and_then(|id| PRESETS.iter().position(|(p, _)| *p == id))
        .map_or(0, |i| i as i32 + 1)
}

/// Replaces the voice preset's filters (0 removes them). New ones go where the old ones were, or
/// before a compressor or limiter so those still catch the effect's peaks.
fn set_voice_preset(filters: &mut Vec<AudioFilterDef>, index: usize) {
    use estream_engine::audio_engine::voice::{PRESETS, preset_filters};
    let at = filters
        .iter()
        .position(|f| f.id.starts_with(VOICE_ID))
        .or_else(|| {
            filters
                .iter()
                .position(|f| f.kind == "compressor" || f.kind == "limiter")
        });
    filters.retain(|f| !f.id.starts_with(VOICE_ID));
    let Some((id, _)) = index.checked_sub(1).and_then(|i| PRESETS.get(i)) else {
        return;
    };
    let at = at.unwrap_or(filters.len()).min(filters.len());
    let added = preset_filters(id)
        .into_iter()
        .map(|(kind, settings)| AudioFilterDef {
            id: format!("{VOICE_ID}{}", uuid::Uuid::now_v7()),
            kind: kind.into(),
            enabled: true,
            settings,
        });
    filters.splice(at..at, added);
}

/// Shown on monitored sounds while Desktop Audio can't leave out Clutch's own playback.
const DOUBLE_AUDIO: &str = "Desktop Audio sends this to the stream a second time while it leaves out the game's sound. Turn off Hear on my speakers, or mute Desktop Audio.";

/// Programs Desktop Audio carries although another source captures them too (see
/// `desktop_audio_doubles` in the capture crate).
fn desktop_audio_doubles() -> Option<(String, Vec<String>)> {
    #[cfg(windows)]
    {
        estream_capture::windows::capture_audio::desktop_audio_doubles()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// "Discord" for "Discord.exe".
fn program_name(exe: &str) -> &str {
    exe.strip_suffix(".exe")
        .or_else(|| exe.strip_suffix(".EXE"))
        .unwrap_or(exe)
}

/// Shown on Desktop Audio while it also carries programs other sources capture.
fn desktop_doubles_text(left_out: &str, also: &[String]) -> String {
    let also: Vec<&str> = also.iter().map(|e| program_name(e)).collect();
    format!(
        "Desktop Audio also sends {}, which another source already captures, so it's heard twice. \
         Windows lets Desktop Audio leave out one program, and it leaves out {}. Mute Desktop \
         Audio, or remove the other source.",
        also.join(" and "),
        program_name(left_out),
    )
}

/// Whether Desktop Audio is leaving out a game or app, so it also captures Clutch's own playback.
fn desktop_audio_busy_leaving_out() -> bool {
    #[cfg(windows)]
    {
        estream_capture::windows::capture_audio::desktop_audio_busy_leaving_out()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// A GPU's name without the trademark marks ("Intel UHD Graphics 770").
fn gpu_name(name: &str) -> String {
    name.replace("(R)", "")
        .replace("(TM)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// An encoder's name in a list, with the GPU that runs it when the PC has more than one
/// ("Intel QuickSync H.264 (Intel UHD Graphics 770)").
fn encoder_choice(
    e: &estream_media::encode::EncoderInfo,
    gpus: &[estream_gpu::GpuInfo],
) -> SharedString {
    let hardware: Vec<_> = gpus.iter().filter(|g| !g.software).collect();
    let on =
        estream_media::encode::vendor(e.name).and_then(|v| hardware.iter().find(|g| g.vendor == v));
    match on {
        Some(g) if hardware.len() > 1 => format!("{} ({})", e.label, gpu_name(&g.name)).into(),
        _ => e.label.into(),
    }
}

/// The Stream section of the settings form: the destination list and the selected
/// destination's editor fields (other fields left default).
fn stream_form(
    dests: &[crate::settings::DestinationConfig],
    selected: Option<usize>,
    gpus: &[estream_gpu::GpuInfo],
) -> SettingsForm {
    use estream_media::{VideoCodec, encode};
    let rows: Vec<DestinationRow> = dests
        .iter()
        .map(|d| DestinationRow {
            name: d.name.clone().into(),
            enabled: d.enabled,
            protocol: protocol_label(&d.stream, false).into(),
        })
        .collect();
    let selected = selected.filter(|i| *i < dests.len());
    let Some(d) = selected.map(|i| &dests[i]) else {
        return SettingsForm {
            destinations: ModelRc::new(VecModel::from(rows)),
            dest_selected: -1,
            ..Default::default()
        };
    };
    let s = &d.stream;
    let encoders = encode::available(s.codec);
    let mut encoder_names = vec![SharedString::from("Automatic (best available)")];
    encoder_names.extend(encoders.iter().map(|e| encoder_choice(e, gpus)));
    let protocol = protocol_label(s, true);
    let warning = match s.validate() {
        // Nothing entered yet: no need to nag.
        Err(_) if s.server.trim().is_empty() && s.key.is_empty() => String::new(),
        Err(problem) => problem,
        Ok(_) => match s.service.max_video_kbps() {
            Some(max) if s.codec == VideoCodec::H264 && s.bitrate_kbps > max => format!(
                "{} accepts at most {max} kbps for H.264; higher bitrates may be rejected.",
                s.service.label()
            ),
            _ => String::new(),
        },
    };
    SettingsForm {
        destinations: ModelRc::new(VecModel::from(rows)),
        dest_selected: selected.map_or(-1, |i| i as i32),
        dest_name: d.name.clone().into(),
        dest_channel: d.channel.clone().into(),
        dest_youtube_feed: match (s.service, d.youtube_feed) {
            (Service::YouTube, crate::settings::YouTubeFeed::Vertical) => 1,
            (Service::YouTube, _) => 0,
            _ => -1,
        },
        stream_services: ModelRc::new(VecModel::from(
            Service::ALL
                .iter()
                .map(|s| SharedString::from(s.label()))
                .collect::<Vec<_>>(),
        )),
        stream_service: Service::ALL
            .iter()
            .position(|v| *v == s.service)
            .unwrap_or(0) as i32,
        dest_offer: (s.service == Service::Custom)
            .then(|| Service::from_server(&s.server))
            .flatten()
            .map_or("", crate::share::platform_name)
            .into(),
        dest_steps: match s.service {
            Service::Facebook => "facebook",
            Service::TikTok => "tiktok",
            _ => "",
        }
        .into(),
        stream_server: s.server.clone().into(),
        stream_key_set: !s.key.is_empty(),
        stream_protocol: protocol.into(),
        stream_warning: warning.into(),
        stream_codec: VideoCodec::ALL
            .iter()
            .position(|c| *c == s.codec)
            .unwrap_or(0) as i32,
        stream_encoders: ModelRc::new(VecModel::from(encoder_names)),
        stream_encoder: encoders
            .iter()
            .position(|e| e.name == s.encoder)
            .map_or(0, |i| i + 1) as i32,
        stream_bitrate: s.bitrate_kbps as f32,
        stream_audio_bitrate: s.audio_bitrate_kbps as f32,
        stream_track: s.audio_track as i32,
        stream_reconnect: s.reconnect,
        stream_size: s.size.index() as i32,
        stream_rate: s.half_fps as i32,
        ..Default::default()
    }
}

fn id_str(id: impl std::fmt::Display) -> SharedString {
    id.to_string().into()
}

/// What the color picker edits.
#[derive(Clone, Debug, PartialEq)]
enum PickerTarget {
    /// A color property of a source.
    Prop {
        source: SourceId,
        key: String,
    },
    /// One color of a source's gradient property.
    Stop {
        source: SourceId,
        key: String,
        index: i32,
    },
    /// Canvas settings: the solid background, or one color of its gradient.
    CanvasBg,
    CanvasStop(i32),
    /// A part's color in "My characters".
    Character(String),
    /// The selected item's fill: its solid color, or one color of its gradient.
    Fill(ItemId),
    FillStop(ItemId, i32),
    /// An edge effect's color on the selected item: `border`, `glow` or `shadow`.
    Mask(ItemId, String),
    /// A color variable in the Variables panel (held until Apply).
    Variable(estream_core::VariableId),
    /// A color input of a short's overlay (Make a short).
    ShortOverlay(String),
}

/// How long the eyedropper waits for a click before giving up.
const EYEDROPPER_LIMIT: Duration = Duration::from_secs(60);

/// The eyedropper while it picks.
struct Eyedropper {
    started: Instant,
    /// When the color under the pointer was last shown.
    polled: Instant,
    /// The color before picking (Esc puts it back).
    start: slint::Color,
    /// Picking from the whole screen (else from the Preview only).
    screen: bool,
}

#[derive(Debug)]
struct Picker {
    target: PickerTarget,
    /// The color when the picker opened (an unchanged color isn't added to recent colors).
    start: Rgba8,
}

/// Most recent colors the picker keeps.
const RECENT_COLORS: usize = 12;

/// Puts `color` first in `recent` (once), keeping at most [`RECENT_COLORS`].
fn remember(recent: &mut Vec<String>, color: String) {
    recent.retain(|c| !c.eq_ignore_ascii_case(&color));
    recent.insert(0, color);
    recent.truncate(RECENT_COLORS);
}

/// The picker's hue ring: hue 0 (red) to the right, increasing clockwise, as in color.slint.
/// The ring is the outer 18 % of the radius.
fn hue_ring_image(size: u32) -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(size, size);
    let half = size as f32 / 2.0;
    let inner = half * 0.82;
    for (i, px) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = (i as u32 % size) as f32 + 0.5 - half;
        let y = (i as u32 / size) as f32 + 0.5 - half;
        let d = x.hypot(y);
        let coverage = ((d - inner).min(half - d) + 0.5).clamp(0.0, 1.0);
        let hue = y.atan2(x).to_degrees().rem_euclid(360.0);
        let [r, g, b] = hsv_to_rgb(hue, 1.0, 1.0);
        *px = slint::Rgba8Pixel::new(r, g, b, (coverage * 255.0).round() as u8);
    }
    slint::Image::from_rgba8(buffer)
}

/// The checkerboard shown behind transparent colors (tiled).
fn checker_image() -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(8, 8);
    for (i, px) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % 8 / 4, i / 8 / 4);
        let v = if (x + y) % 2 == 0 { 255 } else { 200 };
        *px = slint::Rgba8Pixel::new(v, v, v, 255);
    }
    slint::Image::from_rgba8(buffer)
}

/// HSV (hue in degrees, saturation and value 0..1) to 8-bit RGB.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let h = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r, g, b].map(|ch| ((ch + m) * 255.0).round() as u8)
}

/// Frame rates offered in Canvas settings.
const CANVAS_RATES: [(&str, Rational); 8] = [
    ("24 fps", Rational::fps(24)),
    ("25 fps", Rational::fps(25)),
    ("29.97 fps", Rational::new(30000, 1001)),
    ("30 fps", Rational::fps(30)),
    ("48 fps", Rational::fps(48)),
    ("50 fps", Rational::fps(50)),
    ("59.94 fps", Rational::new(60000, 1001)),
    ("60 fps", Rational::fps(60)),
];

/// The distinct preset sizes, for Canvas settings.
fn canvas_sizes() -> Vec<CanvasSize> {
    let mut out: Vec<CanvasSize> = Vec::new();
    for p in PRESETS {
        let (width, height) = (p.width as i32, p.height as i32);
        if out.iter().any(|s| s.width == width && s.height == height) {
            continue;
        }
        let label = if height > width {
            format!("{width} × {height} · vertical")
        } else if presets::is_wide(p.width, p.height) {
            format!("{width} × {height} · wide")
        } else {
            format!("{width} × {height}")
        };
        out.push(CanvasSize {
            label: label.into(),
            width,
            height,
        });
    }
    out
}

/// Commands that scale every top-level item in `canvas`'s scenes by `ratio` (canvas width and
/// height ratios). Positions and bounding boxes follow each axis; scale factors use the smaller
/// ratio so sources keep their shape. Group contents are in group space, so they follow along.
fn scale_items(snapshot: &Project, canvas: CanvasId, ratio: Vec2) -> Vec<Command> {
    let uniform = ratio.x.min(ratio.y);
    snapshot
        .scenes
        .iter()
        .filter(|s| s.canvas == canvas)
        .flat_map(|scene| {
            scene.items.iter().map(move |item| {
                let mut t = item.transform;
                t.position *= ratio;
                if t.bounds_mode == BoundsMode::None {
                    t.scale *= uniform;
                } else {
                    t.bounds *= ratio;
                }
                Command::UpdateItem {
                    scene: scene.id,
                    item: item.id,
                    patch: ItemPatch {
                        transform: Some(t),
                        ..Default::default()
                    },
                }
            })
        })
        .collect()
}

/// Removes template pages that no scene shows. Deleting a template's scenes used to leave them
/// behind (up to 0.27), running unseen.
fn drop_leftover_pages(project: &mut Project) {
    let leftover: Vec<SourceId> = project
        .sources
        .iter()
        .filter(|s| s.kind == "browser" && !s.audio.global)
        .filter(|s| {
            let file = s.settings.get("file").and_then(serde_json::Value::as_str);
            file.is_some_and(|f| {
                f.trim()
                    .starts_with(estream_core::template_files::TEMPLATE_PREFIX)
            })
        })
        .filter(|s| project.items_using(s.id).is_empty())
        .map(|s| s.id)
        .collect();
    if !leftover.is_empty() {
        tracing::info!(
            count = leftover.len(),
            "removed template pages no scene shows"
        );
        project.sources.retain(|s| !leftover.contains(&s.id));
    }
}

/// Deletes an item from a scene. Removing the last use of a source removes the source too
/// (undoable as one step).
fn remove_item_command(snapshot: &Project, scene: SceneId, item: &SceneItem) -> Command {
    match item.source_id() {
        Some(source) if snapshot.items_using(source).len() == 1 => Command::RemoveSource { source },
        _ => Command::RemoveItem {
            scene,
            item: item.id,
        },
    }
}

fn parse_id(s: &str) -> Option<uuid::Uuid> {
    s.parse().ok()
}

fn to_color(c: Rgba8) -> slint::Color {
    slint::Color::from_argb_u8(c.a, c.r, c.g, c.b)
}

fn from_color(c: slint::Color) -> Rgba8 {
    Rgba8::new(c.red(), c.green(), c.blue(), c.alpha())
}

pub(crate) fn parse_hex_color(s: &str) -> Option<Rgba8> {
    let hex = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Rgba8::new((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)),
        8 => Some(Rgba8::new(
            (v >> 24) as u8,
            (v >> 16) as u8,
            (v >> 8) as u8,
            v as u8,
        )),
        _ => None,
    }
}

pub(crate) fn hex(c: Rgba8) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
    }
}

/// Updates a model in place, touching only rows that changed.
/// What a page's sound analysis listens to: a source (or the canvas mix), the canvas, bands.
type PageAudioKey = (Option<SourceId>, CanvasId, usize);

/// A browser source's on-air state, for its page.
struct PageAir {
    on: bool,
    /// When it went off air (and isn't previewed), for the slow-down grace period.
    off_since: Option<Instant>,
    /// Its frame rate is capped.
    capped: bool,
}

fn sync_model<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (i, row) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&row) {
            model.set_row_data(i, row);
        }
    }
}

/// Like [`sync_model`] for filter rows, which hold their parameters in a nested model. A row
/// whose filter is unchanged keeps its parameter model and has it updated in place: a new model
/// would make the UI rebuild the parameter sliders, ending a drag after its first step.
fn sync_filter_model<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    rows: Vec<(T, Vec<FilterParamRow>)>,
    id: impl Fn(&T) -> &SharedString,
    params: impl Fn(&mut T) -> &mut ModelRc<FilterParamRow>,
) {
    let same_filters = model.row_count() == rows.len();
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, (mut row, new_params))| {
            let kept = model
                .row_data(i)
                .filter(|old| same_filters && id(old) == id(&row))
                .map(|mut old| params(&mut old).clone());
            let vm = kept
                .as_ref()
                .and_then(|m| m.as_any().downcast_ref::<VecModel<FilterParamRow>>());
            *params(&mut row) = match (vm, &kept) {
                (Some(vm), Some(m)) => {
                    sync_model(vm, new_params);
                    m.clone()
                }
                _ => ModelRc::new(VecModel::from(new_params)),
            };
            row
        })
        .collect();
    sync_model(model, rows);
}

/// Visible items (into visible groups) whose source has a problem: (item id, source name,
/// reason). Hidden items don't count: viewers don't see them.
fn unavailable_items(
    items: &[SceneItem],
    project: &Project,
    problem: &dyn Fn(SourceId) -> String,
    out: &mut Vec<(String, String, String)>,
) {
    for item in items.iter().filter(|i| i.visible) {
        if let ItemContent::Group { items } = &item.content {
            unavailable_items(items, project, problem, out);
            continue;
        }
        let Some(source) = item.source_id() else {
            continue;
        };
        let reason = problem(source);
        if !reason.is_empty() {
            let name = project
                .source(source)
                .map_or_else(String::new, |s| s.name.clone());
            out.push((id_str(item.id).to_string(), name, reason));
        }
    }
}

/// The scene a macro switches to when that's all it does and a hotkey can start it.
fn switch_macro_scene(m: &estream_project::Macro) -> Option<SceneId> {
    use estream_project::{Step, Trigger};
    match m.steps.as_slice() {
        [Step::SwitchScene { scene, .. }]
            if m.triggers
                .iter()
                .any(|t| matches!(t, Trigger::Hotkey { .. })) =>
        {
            Some(*scene)
        }
        _ => None,
    }
}

/// Each scene's global hotkey, from an enabled macro that only switches to it.
fn scene_hotkeys(
    automation: &estream_project::Automation,
) -> std::collections::HashMap<SceneId, String> {
    use estream_project::Trigger;
    let mut keys = std::collections::HashMap::new();
    for m in automation.macros.iter().filter(|m| m.enabled) {
        let Some(scene) = switch_macro_scene(m) else {
            continue;
        };
        let chord = m.triggers.iter().find_map(|t| match t {
            Trigger::Hotkey { chord } if !chord.is_empty() => Some(chord.to_string()),
            _ => None,
        });
        if let Some(chord) = chord {
            keys.entry(scene).or_insert(chord);
        }
    }
    keys
}

fn unique_name<'a>(base: &str, existing: impl Iterator<Item = &'a str>) -> String {
    let existing: Vec<&str> = existing.collect();
    if !existing.contains(&base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !existing.contains(&name.as_str()))
        .unwrap_or_else(|| base.to_owned())
}

/// Deep copy of an item with fresh IDs (sources are shared, not copied).
fn fresh_ids(item: &SceneItem) -> SceneItem {
    let mut copy = item.clone();
    copy.id = ItemId::new();
    if let ItemContent::Group { items } = &mut copy.content {
        *items = items.iter().map(fresh_ids).collect();
    }
    copy
}

/// A copy of `scene` with fresh ids on canvas `canvas`, its items moved from a canvas of size
/// `from` to one of size `to` (see `interact::rescale`).
fn rescaled_scene(scene: &Scene, name: String, canvas: CanvasId, from: Vec2, to: Vec2) -> Scene {
    let mut copy = Scene::new(name, canvas);
    copy.items = scene
        .items
        .iter()
        .map(|item| {
            let mut item = fresh_ids(item);
            item.transform = crate::interact::rescale(item.transform, from, to);
            item
        })
        .collect();
    copy
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "color" => "Color source",
        "test_pattern" => "Test pattern",
        "group" => "Group",
        "display_capture" => "Display capture",
        "camera" => "Video capture device",
        other => other,
    }
}

/// The preview's notice for the program scene's unavailable sources (item id, name, reason):
/// the first with its reason, then how many more. Empty when there are none.
fn preview_notice(missing: &[(String, String, String)]) -> String {
    let Some((_, name, reason)) = missing.first() else {
        return String::new();
    };
    let mut text = if reason.is_empty() {
        format!("{name} is unavailable")
    } else {
        format!("{name}: {reason}")
    };
    if missing.len() > 1 {
        text.push_str(&format!(" and {} more", missing.len() - 1));
    }
    text
}

/// What waits for the encoder speed test.
#[derive(Clone, Debug, PartialEq)]
enum SpeedFor {
    /// Optimize shows its recommendation.
    Optimize,
    /// First run applied these settings; they are fitted to the encoder if still unchanged.
    FirstRun(Box<crate::performance::Covered>),
}

/// A stream start held back by "Go live anyway?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingStart {
    /// The Go Live button or the Live panel: the Go live window (`ask`) or remembered details.
    GoLive { ask: bool },
    /// A hotkey, the palette, or the Go Live box once its destination is saved.
    Toggle,
}

/// What "Go live anyway?" lists: the program scene's unavailable sources (item id, name,
/// reason) and the microphones' state (as `deck_status::mic_state`: 0 none, 2 all muted).
fn prelive_problems(missing: &[(String, String, String)], mic_state: i32) -> Vec<String> {
    let mut out: Vec<String> = missing
        .iter()
        .map(|(_, name, reason)| {
            if reason.is_empty() {
                format!("{name} is unavailable")
            } else {
                format!("{name}: {reason}")
            }
        })
        .collect();
    match mic_state {
        0 => out.push("No microphone in this setup, so viewers won't hear you".into()),
        2 => out.push("Your microphone is muted".into()),
        _ => {}
    }
    out
}

/// The Go Live box's sign-in button: "Use my <platform> account (name)" when connected,
/// "Sign in with <platform>" when it can sign in, "" when it can't.
fn golive_signin_label(service: Service, connected: Option<&str>) -> String {
    if !matches!(service, Service::Twitch | Service::YouTube | Service::Kick) {
        return String::new();
    }
    match connected {
        Some(name) => format!("Use my {} account ({name})", service.label()),
        None => format!("Sign in with {}", service.label()),
    }
}

fn status_problem(info: Option<&SourceInfo>) -> String {
    match info.map(|i| &i.status) {
        Some(SourceStatus::Unavailable(r)) | Some(SourceStatus::Error(r)) => r.clone(),
        _ => String::new(),
    }
}

/// Tells the UI the window's logical width (the top bar compacts when it is narrow).
fn publish_window_width(w: &AppWindow) {
    let window = w.window();
    let logical = window.size().width as f32 / window.scale_factor();
    if (w.get_window_width() - logical).abs() > 0.5 {
        w.set_window_width(logical);
    }
}

fn key_from_text(text: &str) -> Option<Key> {
    use slint::platform::Key as K;
    let is = |k: K| text == SharedString::from(k).as_str();
    Some(if is(K::Delete) || is(K::Backspace) {
        Key::Delete
    } else if is(K::Escape) {
        Key::Escape
    } else if is(K::UpArrow) {
        Key::Up
    } else if is(K::DownArrow) {
        Key::Down
    } else if is(K::LeftArrow) {
        Key::Left
    } else if is(K::RightArrow) {
        Key::Right
    } else if is(K::F2) {
        Key::F2
    } else {
        let mut chars = text.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        // Ctrl+letter may arrive as an ASCII control character.
        let c = if (c as u32) >= 1 && (c as u32) <= 26 {
            char::from(b'a' + (c as u8) - 1)
        } else {
            c
        };
        Key::Char(c.to_ascii_lowercase())
    })
}

impl App {
    pub fn new(
        window: &AppWindow,
        paths: Paths,
        settings: Settings,
        gpu: GpuContext,
        engine_gpu: GpuContext,
    ) -> Shared {
        let clipper = crate::clips::Clipper::new(&settings.clips, &settings.recording);
        let recordings = estream_clips::Library::open_flat(&settings.recording.folder);
        let twitch = crate::twitch::Session::new(settings.twitch.clone());
        let youtube = crate::youtube::Session::new(settings.youtube.clone());
        let kick = crate::kick::Session::new(settings.kick.clone());
        let rumble = crate::rumble::Session::new(settings.rumble.clone());
        let gpu_card_started = settings.graphics_card.clone();
        crate::livechat::emotes::set_third_party(settings.chat_third_party);
        let livechat = crate::livechat::LiveChat::new(crate::livechat::Accounts {
            twitch: twitch.clone(),
            youtube: youtube.clone(),
            kick: kick.clone(),
            rumble: rumble.clone(),
        });
        let (share_tx, share_rx) = std::sync::mpsc::channel();
        let app = App {
            window: window.as_weak(),
            collection: paths.default_collection(),
            previous_setup: None,
            paths,
            settings,
            gpu,
            engine_gpu,
            engine: None,
            subscription: None,
            scenes_model: Rc::new(VecModel::default()),
            layers_model: Rc::new(VecModel::default()),
            guides_model: Rc::new(VecModel::default()),
            palette_model: Rc::new(VecModel::default()),
            music_tracks: Rc::new(VecModel::default()),
            props_model: Rc::new(VecModel::default()),
            video_filters_model: Rc::new(VecModel::default()),
            audio_filters_model: Rc::new(VecModel::default()),
            props: None,
            props_generation: 0,
            gradient_stop: 0,
            fill_stop: 0,
            picker: None,
            eyedropper: None,
            canvas_bg: estream_core::Paint::default(),
            canvas_bg_stop: 0,
            geoms: Vec::new(),
            selection: None,
            selected_source: None,
            mixer_model: Rc::new(VecModel::default()),
            live_model: Rc::new(VecModel::default()),
            var_model: Rc::new(VecModel::default()),
            var_pending: Default::default(),
            var_all: false,
            var_kept: Default::default(),
            page_air: HashMap::new(),
            countdowns_done: Default::default(),
            page_audio: HashMap::new(),
            live_active_model: Rc::new(VecModel::default()),
            meter_holds: HashMap::new(),
            clipped: Default::default(),
            mixer_at: Instant::now(),
            audio_doubles: None,
            audio_doubles_at: Instant::now(),
            hover: None,
            drag: None,
            mask_edit: None,
            mask_dim: None,
            web_press: None,
            web_hover: None,
            web_focus: None,
            shut_down: false,
            clipboard: None,
            dirty: false,
            last_sequence: 0,
            last_infos: None,
            stats_at: Instant::now(),
            stats_rendered: 0,
            toast_until: None,
            theme_checked_at: Instant::now(),
            recording: None,
            replay: None,
            stream: None,
            stream_dests: Vec::new(),
            end_arm: Default::default(),
            record_arm: Default::default(),
            mics: Vec::new(),
            origin: crate::confirm::Origin::Now,
            dest_selected: None,
            studio: false,
            preview_scene: None,
            last_preview_sequence: 0,
            scene_thumbs: HashMap::new(),
            thumb_at: Instant::now(),
            visibility: Visibility::Focused,
            visibility_at: Instant::now(),
            picture_at: Instant::now(),
            main_picture: None,
            program_picture: None,
            pictures_studio: false,
            card_at: Instant::now(),
            card_picture: Default::default(),
            shader_target: ShaderTarget::Transition,
            current_canvas: None,
            last_output: None,
            last_replay: None,
            last_recording: None,
            api: None,
            api_error: String::new(),
            remote_restart_at: None,
            mcp: None,
            mcp_error: String::new(),
            mcp_restart_at: None,
            vcam: None,
            vcam_install: None,
            vcam_error_shown: false,
            wizard_detected: None,
            wizard_choices: presets::Choices::default(),
            runner: Some(new_runner()),
            auto_selected: None,
            step_target: None,
            step_armed: None,
            auto_recording: None,
            board: Default::default(),
            board_ui: Default::default(),
            macros_shared: Default::default(),
            vars_shared: Default::default(),
            auto_models: AutoModels::default(),
            form_models: FormModels::default(),
            zoom: Default::default(),
            tour: None,
            mask_shapes: Rc::default(),
            monitor: estream_health::Monitor::new(),
            system: estream_health::SystemSampler::start(),
            health_at: Instant::now(),
            clipper,
            recordings,
            markers: None,
            finished_recordings: Vec::new(),
            clip_ask: None,
            clips_ui: crate::clips::ClipsUi::default(),
            clip_fullscreen: None,
            chat: crate::chat::ChatUi::default(),
            chat_sources: Vec::new(),
            chat_has_frame: false,
            chat_people: None,
            chat_page: None,
            livechat,
            chat_lines: Rc::new(VecModel::default()),
            chat_emotes: crate::emotes::ChatEmotes::new(),
            chat_seen: 0,
            chat_count: None,
            event_sounds: None,
            live_sounds: Default::default(),
            missing_sounds: Default::default(),
            overlay: None,
            alert_tests: HashMap::new(),
            talk_keys: crate::talk_keys::TalkKeys::start(),
            talk_watched: Vec::new(),
            chat_tests: HashMap::new(),
            chat_overlays: Vec::new(),
            has_overlays: false,
            overlay_synced: Instant::now(),
            chat_shown: None,
            chat_reply_to: Vec::new(),
            chat_sending: None,
            var_hints: Rc::default(),
            channel: crate::channel::Channel::start(crate::channel::Accounts {
                twitch: twitch.clone(),
                youtube: youtube.clone(),
                kick: kick.clone(),
                rumble: rumble.clone(),
            }),
            kick,
            kick_connect: None,
            stream_fill: Vec::new(),
            golive_signin: None,
            details_key_wait: None,
            pending_start: None,
            pending_uncover: None,
            source_recs: Default::default(),
            characters: None,
            bare_twins: Vec::new(),
            open_accounts: false,
            yt_watch: None,
            yt_created: None,
            details: None,
            mcp_details: Vec::new(),
            details_thumbnail_job: None,
            thumbnail_picture: None,
            details_set_name: String::new(),
            details_model: Rc::new(VecModel::default()),
            details_keys: Rc::new(VecModel::default()),
            share_youtube: HashMap::new(),
            share_links: Vec::new(),
            share_title: String::new(),
            share_live_since: None,
            announcer: crate::share::Announcer::default(),
            share_tx,
            share_rx,
            details_shown: false,
            details_only: Vec::new(),
            yt_start: None,
            viewers: crate::viewers::ViewerCounts::start(crate::viewers::Accounts {
                twitch: twitch.clone(),
                youtube: youtube.clone(),
                rumble: rumble.clone(),
            }),
            rumble,
            rumble_link: String::new(),
            rumble_connect: None,
            rumble_sending: None,
            twitch,
            youtube,
            youtube_connect: None,
            twitch_connect: None,
            signin: None,
            signin_size: (0.0, 0.0),
            clip_rule_game: 0,
            montage_ui: crate::montage::MontageUi::default(),
            short_ui: crate::shorts::ShortUi::default(),
            hardware: Arc::default(),
            encoder_probe: Arc::default(),
            perf_pending: None,
            speed_test: None,
            speed_for: None,
            perf_ticked: Vec::new(),
            perf_revert: None,
            gpu_card_started,
            obs_import: None,
            upload_test: None,
            upload_error: None,
            upload_shown: 0,
            hardware_shown: false,
            toast_action: None,
            update_phase: Arc::default(),
            update_progress: Arc::default(),
            update_seen: crate::update::Phase::Idle,
            update_manual: false,
            // The first check waits until startup has settled.
            update_next_check: Instant::now() + Duration::from_secs(15),
            update_installing: false,
        };
        window.set_scenes(ModelRc::from(app.scenes_model.clone()));
        window.set_layers(ModelRc::from(app.layers_model.clone()));
        window.set_guides(ModelRc::from(app.guides_model.clone()));
        window.set_palette_entries(ModelRc::from(app.palette_model.clone()));
        window.set_props(ModelRc::from(app.props_model.clone()));
        window.set_video_filters(ModelRc::from(app.video_filters_model.clone()));
        window.set_details_sections(ModelRc::from(app.details_model.clone()));
        window.set_details_keys(ModelRc::from(app.details_keys.clone()));
        window.set_mixer_strips(ModelRc::from(app.mixer_model.clone()));
        window.set_live_rows(ModelRc::from(app.live_model.clone()));
        window.set_live_active_rows(ModelRc::from(app.live_active_model.clone()));
        window.set_var_rows(ModelRc::from(app.var_model.clone()));
        window.set_var_kinds(ModelRc::new(VecModel::from(
            crate::variables_ui::kind_labels()
                .into_iter()
                .map(SharedString::from)
                .collect::<Vec<_>>(),
        )));
        Rc::new(RefCell::new(app))
    }

    fn window(&self) -> Option<AppWindow> {
        self.window.upgrade()
    }

    // ------------------------------------------------------------ startup

    /// Decides the startup flow: first-run wizard, crash recovery, or normal load.
    pub fn begin(&mut self) {
        let Some(w) = self.window() else { return };
        if self.api.is_none() && self.api_error.is_empty() {
            self.apply_remote();
        }
        if self.mcp.is_none() && self.mcp_error.is_empty() {
            self.apply_mcp();
        }
        self.apply_theme();
        self.apply_layout(self.settings.layout);
        w.set_inspector_tab(self.settings.inspector.tab.as_str().into());
        w.set_inspector_folds(inspector_folds(&self.settings.inspector.folded));
        let info = &self.gpu.info;
        w.set_gpu_info(format!("{} · {:?}", info.name, info.backend).into());
        w.set_app_version(format!("Clutch {}", crate::update::current().label()).into());
        // Settings → Performance needs the encoders and the machine; probing opens each
        // encoder once, so it runs off the UI thread.
        // The chosen card stays chosen, so it's used again once it's back.
        if let (estream_gpu::Selection::Missing(_), Some(card)) =
            (self.gpu.selection, &self.settings.graphics_card)
        {
            let text = format!(
                "{} wasn't found, so Clutch is using {} (Automatic)",
                gpu_name(&card.name),
                gpu_name(&self.gpu.info.name)
            );
            self.toast(text, true);
        }
        let info = &self.gpu.info;
        let gpu = info.name.clone();
        let integrated = info.device_type == estream_gpu::wgpu::DeviceType::IntegratedGpu;
        let probed = self.encoder_probe.clone();
        crate::encoder_probe::start(
            self.settings.encoder_probe.as_ref(),
            crate::settings::EncoderProbe::key(&self.gpu.gpus),
            move |p| {
                if let Ok(mut slot) = probed.lock() {
                    *slot = Some(p);
                }
            },
        );
        let gpus = self.gpu.gpus.clone();
        let slot = self.hardware.clone();
        let _ = std::thread::Builder::new()
            .name("hardware probe".into())
            .spawn(move || {
                let hw = crate::performance::Hardware::probe(&gpu, integrated, &gpus);
                tracing::info!(found = %hw.summary(), "hardware probed");
                if let Ok(mut s) = slot.lock() {
                    *s = Some(hw);
                }
            });

        self.collection = self
            .settings
            .last_collection
            .clone()
            .filter(|p| p.exists())
            .unwrap_or_else(|| self.paths.default_collection());
        self.rename_untitled();
        self.open_collection();
    }

    /// The first setup was called "Untitled" up to 0.3.1: call it "My setup" (once).
    fn rename_untitled(&mut self) {
        let untitled = self.paths.scenes().join("Untitled.json");
        let renamed = self.paths.default_collection();
        // `self.collection` is the old default when it was the last one open, or the new
        // default when the settings don't say which was.
        let default = self.collection == untitled || self.collection == renamed;
        if !default || !untitled.exists() || renamed.exists() {
            return;
        }
        if std::fs::rename(&untitled, &renamed).is_ok() {
            let _ = std::fs::rename(
                persist::recovery_path(&untitled),
                persist::recovery_path(&renamed),
            );
            self.collection = renamed;
        }
    }

    /// Opens `self.collection`: the first-run setup when it doesn't exist yet, the recovery
    /// prompt when it has unsaved changes from a crash, otherwise the setup itself.
    fn open_collection(&mut self) {
        let Some(w) = self.window() else { return };
        w.set_collection_name(self.collection_name().into());
        self.refresh_setups();

        if !self.collection.exists() {
            w.set_presets(ModelRc::new(VecModel::from(
                PRESETS
                    .iter()
                    .map(|p| Preset {
                        label: p.label.into(),
                        detail: p.detail.into(),
                    })
                    .collect::<Vec<_>>(),
            )));
            w.set_wizard_purposes(ModelRc::new(VecModel::from(
                presets::Purpose::ALL
                    .iter()
                    .map(|p| Preset {
                        label: p.label().into(),
                        detail: p.detail().into(),
                    })
                    .collect::<Vec<_>>(),
            )));
            self.wizard_detected = Some(self.detect_devices());
            self.wizard_choices = presets::Choices::default();
            w.set_wizard_purpose(0);
            self.wizard_purpose_changed(0);
            w.set_startup("wizard".into());
        } else if persist::find_recovery(&self.collection).is_some() {
            w.set_startup("recovery".into());
        } else {
            match persist::load(&self.collection) {
                Ok(loaded) => self.start(loaded.project),
                Err(e) => {
                    tracing::error!(error = %e, "failed to load scene collection");
                    let broken = self.collection.with_extension("broken.json");
                    let _ = std::fs::rename(&self.collection, &broken);
                    self.toast(
                        format!(
                            "Couldn't open the setup ({e}). It was kept as {}.",
                            broken.display()
                        ),
                        true,
                    );
                    self.begin();
                }
            }
        }
    }

    fn collection_name(&self) -> String {
        self.collection
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "My setup".into())
    }

    // ---- Chat ----

    /// Rebuilds the platform pages and the combined chat's readers when the enabled
    /// destinations, their channels or the connected accounts change.
    fn refresh_chat_tabs(&mut self) {
        // A YouTube vertical feed shares its broadcast's chat (the horizontal feed's).
        let enabled: Vec<&crate::settings::DestinationConfig> = self
            .settings
            .destinations
            .iter()
            .filter(|d| d.enabled && !d.is_vertical_feed())
            .collect();
        // The combined chat reads every destination that has chat.
        let twitch_login = self.settings.twitch.as_ref().map(|a| a.login.clone());
        // Every Rumble destination has the connected channel's chat: read it once.
        let first_rumble = enabled
            .iter()
            .position(|d| d.stream.service == Service::Rumble);
        let targets: Vec<crate::livechat::Target> = enabled
            .iter()
            .enumerate()
            .filter(|(i, d)| d.stream.service != Service::Rumble || Some(*i) == first_rumble)
            .map(|(_, d)| d)
            .filter_map(|d| {
                use crate::livechat::Platform;
                let (platform, channel, connected) = match d.stream.service {
                    Service::Kick => (
                        Platform::Kick,
                        d.channel.clone(),
                        self.settings.kick.is_some(),
                    ),
                    Service::Twitch => (
                        Platform::Twitch,
                        Some(d.channel.trim())
                            .filter(|c| !c.is_empty())
                            .map(str::to_owned)
                            .or_else(|| twitch_login.clone())
                            .unwrap_or_default(),
                        self.settings.twitch.is_some(),
                    ),
                    Service::YouTube => (
                        Platform::YouTube,
                        String::new(),
                        self.settings.youtube.is_some(),
                    ),
                    Service::Rumble => (
                        Platform::Rumble,
                        String::new(),
                        self.settings.rumble.is_some(),
                    ),
                    _ => return None,
                };
                Some(crate::livechat::Target {
                    name: d.name.clone(),
                    platform,
                    channel,
                    connected,
                })
            })
            .collect();
        self.livechat.set_targets(targets);
        let services: Vec<(Service, &str)> = enabled
            .iter()
            .map(|d| (d.stream.service, d.channel.as_str()))
            .collect();
        let (names, url) = crate::chat::unreadable(&services).unwrap_or_default();
        if let Some(w) = self.window()
            && (w.get_chat_none() != names || w.get_chat_none_url() != url)
        {
            w.set_chat_none(names.into());
            w.set_chat_none_url(url.into());
        }

        let sources: Vec<(String, estream_media::Service, String)> = enabled
            .iter()
            .map(|d| {
                // YouTube without a live link: the live broadcast of the connected channel.
                let service = d.stream.service;
                let channel = match self.viewers.video(&d.name) {
                    Some(video)
                        if service == Service::YouTube
                            && crate::chat::chat_url(service, &d.channel).is_err() =>
                    {
                        video
                    }
                    _ => d.channel.clone(),
                };
                (d.name.clone(), service, channel)
            })
            .collect();
        if sources == self.chat_sources {
            return;
        }
        self.chat_sources = sources.clone();
        self.chat.set_destinations(sources);
        self.chat_has_frame = false;
        if self.chat_page.is_some_and(|p| p >= self.chat.tabs.len()) {
            self.chat_page = None;
        }
        let Some(w) = self.window() else { return };
        let rows: Vec<crate::ui::ChatTabRow> = self
            .chat
            .tabs
            .iter()
            .map(|t| crate::ui::ChatTabRow {
                name: t.name.clone().into(),
                kind: match t.service {
                    estream_media::Service::Kick => "kick",
                    estream_media::Service::Twitch => "twitch",
                    estream_media::Service::YouTube => "youtube",
                    _ => "",
                }
                .into(),
            })
            .collect();
        w.set_chat_tabs(ModelRc::new(VecModel::from(rows)));
        w.set_chat_selected(self.chat_page.map_or(-1, |p| p as i32));
    }

    /// Off air: stops the chat readers and unloads the platform chat pages. The next stream
    /// starts them again (sign-ins stay in the browser profile).
    fn stop_chat(&mut self) {
        if self.chat_sources.is_empty() && self.livechat.targets().is_empty() {
            return;
        }
        self.livechat.set_targets(Vec::new());
        self.chat_sources.clear();
        self.chat.set_destinations(Vec::new());
        self.chat_has_frame = false;
        self.chat_page = None;
        self.chat_people = None;
        if let Some(w) = self.window() {
            w.set_chat_tabs(ModelRc::new(VecModel::from(
                Vec::<crate::ui::ChatTabRow>::new(),
            )));
            w.set_chat_selected(-1);
        }
    }

    /// Shows a platform's page (`-1`: back to the combined chat).
    pub fn chat_select(&mut self, index: i32) {
        self.chat_page =
            (index >= 0 && (index as usize) < self.chat.tabs.len()).then_some(index as usize);
        if let Some(page) = self.chat_page {
            self.chat.selected = page;
            self.chat_has_frame = false;
            self.chat.show_current();
        }
        if let Some(w) = self.window() {
            w.set_chat_selected(self.chat_page.map_or(-1, |p| p as i32));
        }
    }

    pub fn chat_resized(&mut self, width: f32, height: f32) {
        let size = (
            width.max(0.0).round() as u32,
            height.max(0.0).round() as u32,
        );
        if size != self.chat.size && size.0 > 0 && size.1 > 0 {
            self.chat.size = size;
            if self.chat_page.is_some() {
                self.chat.show_current();
            }
        }
    }

    /// Sends a reply from the combined chat: `target` indexes the "Send to" list.
    pub fn chat_send(&mut self, text: &str, target: i32) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let to = self
            .chat_reply_to
            .get(target.max(0) as usize)
            .copied()
            .flatten();
        self.chat_sending = Some(self.livechat.send(to, text.to_owned()));
    }

    /// While a chat panel is on screen: new messages and reader states for the combined chat, or
    /// the open platform page's frames.
    fn tick_chat(&mut self) {
        let Some(w) = self.window() else { return };
        self.refresh_chat_tabs();
        self.tick_live_chat(&w);
        let Some(page) = self.chat_page else { return };
        self.chat.selected = page;
        let people = self
            .chat
            .current()
            .and_then(|t| self.viewers.chatters(&t.name));
        if people != self.chat_people {
            let (total, names) = people.clone().unwrap_or((0, Vec::new()));
            w.set_chat_people_total(if people.is_some() {
                total.min(i32::MAX as u64) as i32
            } else {
                -1
            });
            w.set_chat_people(ModelRc::new(VecModel::from(
                names
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<Vec<_>>(),
            )));
            self.chat_people = people;
        }
        let message = match self.chat.current() {
            None => String::new(),
            Some(tab) => match &tab.url {
                Err(hint) => (*hint).to_owned(),
                Ok(_) => String::new(),
            },
        };
        if !message.is_empty() {
            w.set_chat_message(message.into());
            return;
        }
        if self.chat.page().is_none() {
            self.chat.show_current();
        }
        let Some(page) = self.chat.page() else { return };
        if let Some((width, height, rgba)) = page.latest() {
            let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                rgba, width, height,
            );
            w.set_chat_frame(slint::Image::from_rgba8(buffer));
            self.chat_has_frame = true;
        }
        let message = match self.chat.page().and_then(|p| p.error()) {
            Some(e) => format!("The chat didn't load: {e}"),
            None if !self.chat_has_frame => "Loading chat…".to_owned(),
            None => String::new(),
        };
        w.set_chat_message(message.into());
    }

    /// Starts the overlay server once (with a token made on first use and kept in settings).
    fn start_overlay_server(&mut self) {
        if self.overlay.is_some() {
            return;
        }
        if self.settings.overlay_token.is_empty() {
            self.settings.overlay_token = crate::overlay::new_token();
            self.settings.save(&self.paths.settings());
        }
        match crate::overlay::OverlayServer::start(
            self.settings.overlay_port,
            &self.settings.overlay_token,
        ) {
            Ok(server) => self.overlay = Some(server),
            Err(e) => tracing::warn!(error = %e, "overlay server didn't start; Alerts won't show"),
        }
    }

    /// Keeps each Alerts and Chat overlay source's page settings current and plays Test presses
    /// (a few times a second).
    fn tick_overlays(&mut self) {
        if std::mem::take(&mut self.open_accounts) {
            self.open_stream_settings();
        }
        // The Alerts inspector's note follows the connected accounts.
        crate::overlay::alerts::set_account_connected(
            self.settings.twitch.is_some()
                || self.settings.youtube.is_some()
                || self.settings.kick.is_some()
                || self.settings.rumble.is_some(),
        );
        self.handle_page_requests();
        if self.overlay_synced.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.overlay_synced = Instant::now();
        self.check_countdowns();
        // The Studio panel and the Automation page's Variables tab show the same rows.
        if self
            .window()
            .is_some_and(|w| w.get_variables_open() || w.get_automation_open())
        {
            self.sync_variables(false);
        }
        let (title, category) = self.setup_title_category();
        let (Some(server), Some(engine)) = (&self.overlay, &self.engine) else {
            return;
        };
        use crate::overlay::alerts;
        let snapshot = engine.snapshot();
        // Push to talk keys of the setup's sources.
        let talk: Vec<(SourceId, String)> = snapshot
            .sources
            .iter()
            .filter_map(|d| {
                let p = d.audio.push_to_talk.as_ref()?;
                (!p.key.is_empty()).then(|| (d.id, p.key.clone()))
            })
            .collect();
        if talk != self.talk_watched {
            self.talk_keys.set(talk.clone());
            self.talk_watched = talk;
        }
        let resolved = |def: &estream_project::SourceDef| {
            estream_project::variables::resolve(&def.settings, &def.bindings, &snapshot.variables)
        };
        let mut keep = Vec::new();
        for def in snapshot.sources.iter().filter(|d| d.kind == alerts::KIND) {
            let id = def.id.to_string();
            let settings = resolved(def);
            server.set_config(&id, alerts::config(&settings, server));
            let presses = alerts::test_presses(&def.settings);
            let mut counts: Vec<i64> = presses.iter().map(|(_, n)| *n).collect();
            // Last: the "Open Settings → Stream" button shown without an account.
            counts.push(alerts::accounts_presses(&def.settings));
            if let Some(seen) = self.alert_tests.get(&def.id) {
                for ((kind, n), before) in presses.iter().zip(seen) {
                    if n != before {
                        let event = alerts::sample(*kind);
                        let msg =
                            alerts::alert_message(&event, crate::livechat::Platform::Twitch, true);
                        server.send(Some(&id), &msg);
                    }
                }
                if seen.len() == counts.len() && seen.last() != counts.last() {
                    self.open_accounts = true;
                }
            }
            self.alert_tests.insert(def.id, counts);
            keep.push(id);
        }
        self.alert_tests
            .retain(|id, _| keep.contains(&id.to_string()));
        use crate::overlay::chat;
        self.chat_overlays.clear();
        for def in snapshot.sources.iter().filter(|d| d.kind == chat::KIND) {
            let id = def.id.to_string();
            let settings = resolved(def);
            server.set_config(&id, chat::config(&settings));
            // Test: sample lines, so the style can be set off air.
            let presses = chat::test_presses(&def.settings);
            if self
                .chat_tests
                .insert(def.id, presses)
                .is_some_and(|seen| seen != presses)
            {
                for m in chat::samples(presses) {
                    if chat::shows(&settings, &m) {
                        server.send_kept(&id, &chat::page_message(&m));
                    }
                }
            }
            self.chat_overlays.push((id.clone(), settings));
            keep.push(id);
        }
        self.chat_tests
            .retain(|id, _| keep.contains(&id.to_string()));
        // Alerts and Chat overlays need the live chat; local pages don't.
        self.has_overlays = !keep.is_empty();
        // Text sources' placeholders ({game}, {uptime}, {time}…).
        let now = crate::variables_ui::now_ms();
        let text_vars = estream_capture::media::text_vars::Vars {
            variables: snapshot.variables.clone(),
            title: title.clone(),
            category: category.clone(),
            stream_started_ms: self
                .stream
                .as_ref()
                .map(|s| (now - s.elapsed().as_millis() as i64) / 1000 * 1000),
            time: chrono::Local::now().format("%-I:%M %p").to_string(),
            channel: self.channel.values().clone(),
        };
        // The suggestion list shows the same values.
        *self.var_hints.borrow_mut() = crate::var_hints::hints(&text_vars, now);
        estream_capture::media::text_vars::set(text_vars);
        // Every variable, for pages: the setup's own, the built-in title and category, and the
        // channel's (counts as numbers).
        let mut vars = estream_project::variables::to_page(&snapshot.variables);
        vars.insert("title".into(), title.into());
        vars.insert("category".into(), category.into());
        for (name, value) in self.channel.values() {
            let value = match value.parse::<f64>() {
                Ok(n) if !value.is_empty() => serde_json::json!(n),
                _ => serde_json::json!(value),
            };
            vars.insert(name.clone(), value);
        }
        server.set_variables(&serde_json::Value::Object(vars));
        // Browser sources: where they're on air (pages are told, and slow down off air), and
        // the field values of local pages that list fields.
        use crate::overlay::live;
        use estream_capture::media::{browser, page_fields};
        let grace = Duration::from_millis(u64::from(snapshot.transition.duration_ms) + 500);
        let preview = self.preview_scene;
        let mut pages = Vec::new();
        let mut listening = Vec::new();
        for def in snapshot.sources.iter().filter(|d| d.kind == "browser") {
            let id = def.id.to_string();
            let settings = resolved(def);
            pages.push(id.clone());
            let canvases = live::on_air(&snapshot, def.id);
            server.set_state(Some(&id), "air", &live::air_message(&snapshot, &canvases));
            let on = !canvases.is_empty();
            let previewed = preview.is_some_and(|s| live::scene_shows(&snapshot, s, def.id));
            let air = self.page_air.entry(def.id).or_insert(PageAir {
                on,
                off_since: None,
                capped: false,
            });
            if on
                && !air.on
                && settings
                    .get("reload_on_show")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
            {
                browser::reload(&id);
            }
            air.on = on;
            let cap = if on || previewed || !browser::slows_off_air(&settings) {
                air.off_since = None;
                false
            } else {
                air.off_since.get_or_insert_with(Instant::now).elapsed() >= grace
            };
            if cap != air.capped {
                browser::set_rate_cap(&id, cap.then_some(1));
                air.capped = cap;
            }
            let file = settings.get("file").and_then(serde_json::Value::as_str);
            let Some(file) = file.map(str::trim).filter(|f| !f.is_empty()) else {
                continue;
            };
            if let Some(Ok(m)) = page_fields::load(&page_fields::resolve(file)) {
                server.set_config(
                    &id,
                    m.values(&settings, &snapshot.variables, &|p| server.asset_url(p)),
                );
                // Sound analysis, only while a page that asks for it is open.
                if let Some(ask) = &m.audio
                    && server.has_page(&id)
                {
                    let canvas = match &ask.canvas {
                        Some(name) => snapshot.canvases.iter().find(|c| c.name == *name),
                        None => snapshot.canvases.first(),
                    };
                    let source = match &ask.source {
                        Some(name) => snapshot
                            .sources
                            .iter()
                            .find(|s| s.name == *name)
                            .map(|s| Some(s.id)),
                        None => Some(None),
                    };
                    if let (Some(canvas), Some(source)) = (canvas, source) {
                        let key = (source, canvas.id, ask.band_count());
                        if self.page_audio.get(&def.id).map(|(k, _)| k) != Some(&key) {
                            self.page_audio.remove(&def.id);
                            match crate::overlay::audio::start(
                                source,
                                key.2,
                                id.clone(),
                                server.sender(),
                            ) {
                                Ok((sink, analysis)) => {
                                    engine.add_track_sink(canvas.id, sink);
                                    self.page_audio.insert(def.id, (key, analysis));
                                }
                                Err(e) => {
                                    tracing::warn!(error = %e, "page sound analysis didn't start")
                                }
                            }
                        }
                        listening.push(def.id);
                    }
                }
                keep.push(id);
            }
        }
        self.page_audio.retain(|id, _| listening.contains(id));
        self.page_air
            .retain(|id, _| pages.contains(&id.to_string()));
        // Streaming and recording, for uptime.
        let now = crate::variables_ui::now_ms();
        // Whole seconds, so the message only changes when an output starts or stops.
        let since = |elapsed: Duration| (now - elapsed.as_millis() as i64 + 500) / 1000 * 1000;
        let outputs = serde_json::json!({
            "streaming": self.stream.is_some(),
            "started_at_ms": self.stream.as_ref().map(|s| since(s.elapsed())),
            "recording": self.recording.is_some(),
            "recording_started_at_ms": self.recording.as_ref().map(|r| since(r.elapsed())),
        });
        server.set_state(None, "outputs", &outputs);
        crate::overlay::retain_pages(&pages);
        server.retain_states(&pages);
        server.retain_sources(&keep);
    }

    /// Variables pages set with `Clutch.set`, when their source lets them; refused ones are
    /// answered with an `error` message.
    fn handle_page_requests(&mut self) {
        let (Some(server), Some(engine)) = (&self.overlay, &self.engine) else {
            return;
        };
        let requests = server.take_requests();
        if requests.is_empty() {
            return;
        }
        let mut changed = false;
        for (source, msg) in requests {
            let snapshot = engine.snapshot();
            let allowed = snapshot
                .sources
                .iter()
                .find(|s| s.id.to_string() == source)
                .is_some_and(|s| {
                    s.kind == "browser"
                        && s.settings
                            .get("page_sets")
                            .and_then(serde_json::Value::as_bool)
                            == Some(true)
                });
            let name = msg
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let value = msg.get("value").cloned().unwrap_or_default();
            let result = if allowed {
                Command::set_variable(&snapshot, name, &value)
                    .and_then(|c| engine.execute(c).map_err(|e| e.to_string()))
                    .map(|_| ())
            } else {
                Err("this page isn't allowed to change variables: turn on \"Page can change variables\" on its source".into())
            };
            match result {
                Ok(()) => changed = true,
                Err(e) => {
                    let reply = serde_json::json!({ "type": "error", "error": { "name": name, "message": e } });
                    server.send(Some(&source), &reply.to_string());
                }
            }
        }
        if changed {
            self.dirty = true;
            self.overlay_synced = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Scene changes and stream info edits reach pages at once: scene changes as a
    /// `transition` message, and the next overlay sync runs now (on air, info).
    fn tell_pages(&mut self, changes: &[estream_engine::Change]) {
        use estream_engine::Change;
        let scene_changed = changes.iter().find_map(|c| match c {
            Change::ActiveSceneChanged { scene, .. } => Some(*scene),
            _ => None,
        });
        let vars_changed = changes
            .iter()
            .any(|c| matches!(c, Change::VariablesChanged { .. }));
        // Macros waiting for a variable to change.
        let values: Vec<estream_core::VariableId> = changes
            .iter()
            .filter_map(|c| match c {
                Change::VariablesChanged { ids, values: true } => Some(ids.iter().copied()),
                _ => None,
            })
            .flatten()
            .collect();
        if !values.is_empty()
            && let Some(engine) = &self.engine
            && let Some(mut runner) = self.runner.take()
        {
            let snapshot = engine.snapshot();
            for id in values {
                if let Some(v) = estream_project::variables::by_id(&snapshot.variables, id) {
                    runner.variable_changed(&v.name, Instant::now());
                }
            }
            self.runner = Some(runner);
        }
        if scene_changed.is_none() && !vars_changed {
            return;
        }
        self.overlay_synced = Instant::now() - Duration::from_secs(1);
        let (Some(scene), Some(server), Some(engine)) =
            (scene_changed, &self.overlay, &self.engine)
        else {
            return;
        };
        let snapshot = engine.snapshot();
        let t = &snapshot.transition;
        let point_ms = match &t.kind {
            estream_project::TransitionKind::Stinger { point_ms, .. } => *point_ms,
            estream_project::TransitionKind::Cut => 0,
            _ => t.duration_ms / 2,
        };
        let name = scene
            .and_then(|s| snapshot.scenes.iter().find(|x| x.id == s))
            .map(|s| s.name.clone());
        let msg = serde_json::json!({
            "type": "transition",
            "transition": {
                "to_scene": name,
                "kind": t.kind.label(),
                "duration_ms": t.duration_ms,
                "point_ms": point_ms,
            },
        });
        server.send(None, &msg.to_string());
    }

    /// Plays the sound chosen for `kind` on the monitoring device, or Clutch's built-in one when
    /// none is set (or its file is gone); the system chime when even that can't be had.
    fn play_event_sound(&mut self, kind: crate::livechat::event::StreamEventKind) {
        let chosen = self.settings.event_sounds.get(&kind).cloned().filter(|p| {
            let found = p.is_file();
            if !found && self.missing_sounds.insert(p.clone()) {
                tracing::warn!(path = %p.display(), "event sound file is missing; built-in sound instead");
            }
            found
        });
        let Some(path) = chosen.or_else(|| crate::overlay::alerts::builtin_sound(kind)) else {
            crate::livechat::chime();
            return;
        };
        self.play_on_monitor(&path, self.settings.event_sound_volume);
    }

    /// Plays a sound about a problem while live, whether or not it is switched on.
    fn play_live_sound(&mut self, sound: crate::live_sounds::LiveSound) {
        if let Some(path) = sound.path() {
            self.play_on_monitor(&path, self.settings.live_sounds.volume);
        }
    }

    /// Plays the sounds due for the stream's connections and the microphones.
    fn check_live_sounds(&mut self) {
        use estream_media::StreamState;
        let now = Instant::now();
        let destinations: Vec<_> = self.stream.as_ref().map_or_else(Vec::new, |s| {
            s.destinations()
                .iter()
                .enumerate()
                .map(|(k, d)| (k, d.state(), d.error().is_some()))
                .collect()
        });
        let live = destinations
            .iter()
            .any(|(_, s, _)| matches!(s, StreamState::Live | StreamState::Reconnecting));
        let muted = live
            && self.engine.as_ref().is_some_and(|engine| {
                let snapshot = engine.snapshot();
                let muted: Vec<bool> = self
                    .mics
                    .iter()
                    .filter_map(|id| snapshot.source(*id))
                    .map(|s| s.audio.muted)
                    .collect();
                crate::deck_status::mic_state(&muted) == 2
            });
        let due = [
            self.live_sounds.connections(now, &destinations),
            self.live_sounds.microphones(now, muted),
        ];
        for sound in due.into_iter().flatten() {
            if self.settings.live_sounds.on(sound) {
                tracing::info!(?sound, "live sound");
                self.play_live_sound(sound);
            }
        }
    }

    /// Whether Desktop Audio is on and would capture what Clutch plays to the speakers. On the
    /// default device Windows leaves Clutch out, unless it is leaving out a game or app instead.
    fn desktop_audio_hears_clutch(&self) -> bool {
        let leaves_out = cfg!(windows) && !desktop_audio_busy_leaving_out();
        self.engine.as_ref().is_some_and(|e| {
            let snapshot = e.snapshot();
            snapshot
                .sources
                .iter()
                .filter(|s| s.kind == "audio_output" && !s.audio.muted)
                .any(|s| {
                    let device = s.settings.get("device").and_then(|d| d.as_str());
                    match device.filter(|d| !d.is_empty()) {
                        Some(device) => device == snapshot.audio.monitor_device,
                        None => !leaves_out,
                    }
                })
        })
    }

    /// Plays a sound file on the monitoring device.
    fn play_on_monitor(&mut self, path: &std::path::Path, volume: f32) {
        let device = self.monitor_device();
        if self
            .event_sounds
            .as_ref()
            .is_none_or(|p| p.device() != device)
        {
            self.event_sounds = Some(estream_media::sounds::SoundPlayer::start(&device));
        }
        if let Some(player) = &self.event_sounds {
            player.play(path, volume);
        }
    }

    /// The device event sounds and clip playback are heard on: the monitoring device (empty =
    /// default output).
    fn monitor_device(&self) -> String {
        self.engine
            .as_ref()
            .map(|e| e.snapshot().audio.monitor_device.clone())
            .unwrap_or_default()
    }

    /// Starts the macros waiting for these channel variables to change.
    fn channel_changed(&mut self, names: &[&str]) {
        if names.is_empty() {
            return;
        }
        if let Some(runner) = &mut self.runner {
            for name in names {
                runner.variable_changed(name, Instant::now());
            }
        }
    }

    /// The combined chat: adds new messages to the list, and updates the reader states and the
    /// "Send to" choices when they change.
    fn tick_live_chat(&mut self, w: &AppWindow) {
        use crate::livechat::{Platform, State};
        let feed = self.livechat.feed().clone();
        let (new, seen) = feed.since(self.chat_seen);
        self.chat_seen = seen;
        let said = new
            .iter()
            .filter(|m| m.event.is_none() && m.removal.is_none())
            .count();
        self.count_chat(said);
        // One sound per batch, for the first event in it.
        let sound_for = new
            .iter()
            .find_map(|m| m.event.as_ref().map(|e| e.kind))
            .filter(|_| self.settings.chat_chime);
        for m in new {
            if let Some(event) = &m.event {
                // Channel variables first, so a macro this event starts reads its event.*.
                let changed = self.channel.event(event, m.platform);
                self.channel_changed(&changed);
                if let Some(runner) = &mut self.runner {
                    runner.stream_event(event.kind, m.platform.key(), event.amount, Instant::now());
                }
            }
            if let Some(server) = &self.overlay {
                if let Some(event) = &m.event {
                    let msg = crate::overlay::alerts::alert_message(event, m.platform, false);
                    server.send(None, &msg);
                }
                let mut line = None;
                for (id, settings) in &self.chat_overlays {
                    if crate::overlay::chat::shows(settings, &m) {
                        let line =
                            line.get_or_insert_with(|| crate::overlay::chat::page_message(&m));
                        server.send_kept(id, line);
                    }
                }
            }
            // A moderator's removal: the overlay drops the lines; the panel keeps its list.
            if m.removal.is_some() {
                continue;
            }
            let parts = if self.settings.chat_emotes {
                m.parts
            } else {
                Vec::new()
            };
            let (pieces, body_height) = self.chat_emotes.push(parts);
            self.chat_lines.push(crate::ui::ChatLine {
                event: m.event.is_some(),
                kind: m.platform.key().into(),
                author: m.author.into(),
                author_color: parse_color(&m.color)
                    .unwrap_or(slint::Color::from_rgb_u8(0x8e, 0xc5, 0xff)),
                text: m.text.into(),
                time: m.time.format("%-I:%M %p").to_string().into(),
                pieces,
                body_height,
            });
        }
        if let Some(kind) = sound_for {
            self.play_event_sound(kind);
        }
        // Keep the list as long as the feed.
        while self.chat_lines.row_count() > 300 {
            self.chat_lines.remove(0);
            self.chat_emotes.pop_front();
        }
        if let Some(ms) = self.chat_emotes.tick(
            &self.chat_lines,
            w.get_chat_visible(),
            self.settings.chat_animate,
        ) {
            w.set_chat_emote_ms(ms);
        }
        let states = feed.states();
        let rows: Vec<crate::ui::ChatStateRow> = states
            .iter()
            .map(|(name, platform, state)| crate::ui::ChatStateRow {
                kind: platform.key().into(),
                name: name.clone().into(),
                state: match state {
                    State::Connecting => 0,
                    State::Reading => 1,
                    State::Waiting(_) => 2,
                },
                note: match state {
                    State::Waiting(why) => why.clone().into(),
                    _ => SharedString::new(),
                },
            })
            .collect();
        let mut platforms: Vec<Platform> = Vec::new();
        for (_, p, _) in &states {
            if !platforms.contains(p) {
                platforms.push(*p);
            }
        }
        let mut reply_to: Vec<Option<Platform>> = vec![None];
        reply_to.extend(
            platforms
                .iter()
                .filter(|p| p.takes_replies())
                .map(|p| Some(*p)),
        );
        // Rumble's chat can only be read; the "Send to" box says so (it has room for few words).
        let everyone = match (
            platforms.contains(&Platform::Rumble),
            platforms.iter().any(|p| p.takes_replies()),
        ) {
            (true, true) => "All but Rumble",
            (true, false) => "Read-only",
            _ => "All platforms",
        };
        let shown = (rows.clone(), reply_to.clone(), self.settings.chat_chime);
        if self.chat_shown.as_ref() != Some(&shown) {
            let targets: Vec<SharedString> = reply_to
                .iter()
                .map(|p| p.map_or(everyone, |p| p.name()).into())
                .collect();
            w.set_chat_live(crate::ui::ChatLive {
                messages: ModelRc::from(self.chat_lines.clone()),
                states: ModelRc::new(VecModel::from(rows)),
                targets: ModelRc::new(VecModel::from(targets)),
                read_only: reply_to.len() == 1 && platforms.contains(&Platform::Rumble),
                chime: self.settings.chat_chime,
            });
            self.chat_reply_to = reply_to;
            self.chat_shown = Some(shown);
        }
    }

    /// Turns the event chime on or off (kept in settings).
    pub fn chat_toggle_chime(&mut self) {
        self.settings.chat_chime = !self.settings.chat_chime;
        self.settings.save(&self.paths.settings());
        // Shows the new state on the next tick.
        self.chat_shown = None;
    }

    /// Reports the platforms a reply couldn't be sent to.
    fn tick_chat_send(&mut self) {
        let Some(rx) = &self.chat_sending else { return };
        match rx.try_recv() {
            Ok(problems) => {
                self.chat_sending = None;
                if !problems.is_empty() {
                    self.toast(problems.join(". "), true);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.chat_sending = None,
        }
    }

    // ---- Twitch account ----

    /// Starts connecting Twitch: Twitch's page opens in a dialog inside Clutch, so logging in
    /// there also signs in the Twitch chat tab.
    fn twitch_connect(&mut self) {
        self.twitch_connect = Some((crate::twitch::Connecting::start(), String::new()));
        self.signin = None;
        if let Some(w) = self.window() {
            w.set_signin_title("Connect Twitch".into());
            w.set_signin_hint(
                "Log in to Twitch and approve Clutch. Your Twitch chat tab signs in too.".into(),
            );
            w.set_signin_message("Contacting Twitch…".into());
            w.set_signin_open(true);
        }
        self.refresh_settings_form();
    }

    fn twitch_disconnect(&mut self) {
        self.twitch_cancel();
        self.twitch.set(None);
        self.settings.twitch = None;
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    /// Stops a sign-in in progress and closes its dialog.
    fn twitch_cancel(&mut self) {
        self.twitch_connect = None;
        self.close_signin();
        self.refresh_settings_form();
    }

    fn close_signin(&mut self) {
        self.signin = None;
        if let Some(w) = self.window() {
            w.set_signin_open(false);
        }
    }

    /// Follows a sign-in in progress, and saves tokens the viewer counts renewed.
    fn tick_twitch(&mut self) {
        use crate::twitch::Connect;
        if let Some(account) = self.twitch.take_change() {
            if account.is_none() {
                self.toast(
                    "Your Twitch sign-in expired. Connect again in Settings → Stream.".into(),
                    true,
                );
            }
            self.settings.twitch = account;
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
        }
        if let Some(dialog) = &mut self.signin
            && let Some(w) = self.window.upgrade()
        {
            let (image, message) = dialog.frame();
            if let Some(image) = image {
                w.set_signin_frame(image);
            }
            w.set_signin_message(message.into());
        }
        let Some((connecting, opened)) = &self.twitch_connect else {
            return;
        };
        match connecting.state() {
            Connect::Starting => {}
            Connect::Code { code, uri } => {
                if *opened != code {
                    if let Some((_, opened)) = &mut self.twitch_connect {
                        *opened = code;
                    }
                    let open = self.window().is_some_and(|w| w.get_signin_open());
                    if open {
                        let mut dialog = crate::chat::WebDialog::new("panel:signin:twitch", &uri);
                        dialog.resized(self.signin_size.0, self.signin_size.1);
                        self.signin = Some(dialog);
                    }
                    self.refresh_settings_form();
                }
            }
            Connect::Done(account) => {
                self.twitch_connect = None;
                self.close_signin();
                // Twitch destinations without a channel use the connected one.
                for d in &mut self.settings.destinations {
                    if d.stream.service == Service::Twitch && d.channel.trim().is_empty() {
                        d.channel = account.login.clone();
                    }
                }
                self.toast(format!("Connected to Twitch as {}", account.login), false);
                self.twitch.set(Some(account.clone()));
                self.settings.twitch = Some(account);
                self.settings.save(&self.paths.settings());
                self.viewers.refresh();
                self.channel.refresh();
                // The chat tab picks up the login made in the dialog.
                self.chat.reload_service(Service::Twitch);
                self.refresh_settings_form();
                self.fill_empty_keys(Service::Twitch);
            }
            Connect::Failed(e) => {
                self.twitch_connect = None;
                self.close_signin();
                self.toast(e, true);
                self.refresh_settings_form();
            }
        }
    }

    /// Opens Twitch's page for the code in the default browser instead.
    fn twitch_open(&mut self) {
        let uri = match self.twitch_connect.as_ref().map(|(c, _)| c.state()) {
            Some(crate::twitch::Connect::Code { uri, .. }) => uri,
            _ => return,
        };
        self.close_signin();
        if let Err(e) = crate::shell::open_url(&uri) {
            self.toast(format!("Couldn't open your browser: {e}"), true);
        }
    }

    /// Opens a sign-in page in the default browser, or copies its link (`copy`) so it can be
    /// opened in any browser on this PC.
    fn signin_link(&mut self, url: &str, copy: bool) {
        if copy {
            match crate::shell::copy_text(url) {
                Ok(()) => self.toast("Sign-in link copied: open it in any browser".into(), false),
                Err(e) => self.toast(format!("Couldn't copy the link: {e}"), true),
            }
        } else if let Err(e) = crate::shell::open_url(url) {
            self.toast(format!("Couldn't open your browser: {e}"), true);
        }
    }

    pub fn signin_resized(&mut self, width: f32, height: f32) {
        self.signin_size = (width, height);
        if let Some(dialog) = &mut self.signin {
            dialog.resized(width, height);
        }
    }

    // ---- YouTube account ----

    /// Starts connecting YouTube. Google's sign-in opens in the default browser (Google doesn't
    /// allow signing in inside apps), which hands the result back to Clutch. `copy`: copy the
    /// link instead, for another browser.
    fn youtube_connect(&mut self, copy: bool) {
        match crate::youtube::Connecting::start() {
            Ok(connecting) => {
                self.signin_link(connecting.url(), copy);
                self.youtube_connect = Some(connecting);
            }
            Err(e) => self.toast(e, true),
        }
        self.refresh_settings_form();
    }

    /// The own Google project was turned on or off, or its ID or secret changed: use it from now
    /// on. A YouTube sign-in made with the other project can't be renewed, so it is let go.
    fn youtube_client_changed(&mut self) {
        crate::youtube::set_own_client(self.settings.youtube_client.as_ref());
        let own = self
            .settings
            .youtube_client
            .as_ref()
            .is_some_and(crate::youtube::OwnClient::ready);
        let mismatched = self
            .settings
            .youtube
            .as_ref()
            .is_some_and(|a| a.own_client != own);
        if mismatched {
            crate::youtube_quota::project_changed();
            self.youtube_disconnect();
            self.toast(
                "Connect YouTube again: the sign-in belongs to the other Google project".into(),
                false,
            );
            return;
        }
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    fn youtube_disconnect(&mut self) {
        self.youtube_connect = None;
        self.youtube.set(None);
        self.settings.youtube = None;
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    /// Follows a sign-in in progress, and saves tokens the viewer counts renewed.
    fn tick_youtube(&mut self) {
        use crate::youtube::Connect;
        if let Some(account) = self.youtube.take_change() {
            if account.is_none() {
                self.toast(
                    "Your YouTube sign-in expired. Connect again in Settings → Stream.".into(),
                    true,
                );
            }
            self.settings.youtube = account;
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
        }
        let Some(connecting) = &self.youtube_connect else {
            return;
        };
        match connecting.state() {
            Connect::Waiting => {}
            Connect::Done(account) => {
                self.youtube_connect = None;
                self.toast(
                    format!("Connected to YouTube as {}", account.channel),
                    false,
                );
                self.youtube.set(Some(account.clone()));
                self.settings.youtube = Some(account);
                self.settings.save(&self.paths.settings());
                self.viewers.refresh();
                self.channel.refresh();
                self.refresh_settings_form();
                self.fill_empty_keys(Service::YouTube);
            }
            Connect::Failed(e) => {
                self.youtube_connect = None;
                self.toast(e, true);
                self.refresh_settings_form();
            }
        }
    }

    // ---- Stream details from the account, and YouTube's live status ----

    /// Fills the selected destination's server and key from its connected account.
    fn account_fill(&mut self) {
        if let Some(index) = self.dest_selected {
            self.fill_from_account(index);
            self.toast("Getting your stream key…".into(), false);
        }
    }

    /// After connecting an account: fills the key of that platform's destinations that have none.
    fn fill_empty_keys(&mut self, service: Service) {
        let waiting = self.golive_signin;
        let empty: Vec<usize> = (self.settings.destinations.iter().enumerate())
            .filter(|(i, d)| {
                d.stream.service == service
                    && (d.stream.key.trim().is_empty() || waiting == Some(*i))
            })
            .map(|(i, _)| i)
            .collect();
        for index in empty {
            self.fill_from_account(index);
        }
    }

    /// Fills a destination's server and key from its connected account (in the background;
    /// [`Self::tick_stream_fill`] applies the result).
    fn fill_from_account(&mut self, index: usize) {
        let Some(d) = self.settings.destinations.get(index) else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let service = d.stream.service;
        let vertical = d.is_vertical_feed();
        let (twitch, youtube, kick) =
            (self.twitch.clone(), self.youtube.clone(), self.kick.clone());
        let _ = std::thread::Builder::new()
            .name("estream-stream-fill".into())
            .spawn(move || {
                let result = match service {
                    Service::YouTube if vertical => youtube
                        .vertical_stream_setup()
                        .map(|s| (Some(s.server), s.key)),
                    Service::YouTube => youtube.stream_setup().map(|s| (Some(s.server), s.key)),
                    Service::Twitch => twitch.stream_key().map(|k| (None, k)),
                    Service::Kick => kick.stream_setup().map(|(s, k)| (Some(s), k)),
                    _ => Err("This platform can't give its stream key to Clutch".into()),
                };
                let _ = tx.send(result);
            });
        self.stream_fill.push((index, rx));
    }

    /// Adds a vertical feed for the selected (horizontal) YouTube destination: the same
    /// settings on the first canvas taller than it is wide, its key from the account.
    fn add_vertical_feed(&mut self) {
        let Some(source) = self
            .dest_selected
            .and_then(|i| self.settings.destinations.get(i))
            .filter(|d| d.stream.service == Service::YouTube && !d.is_vertical_feed())
        else {
            return;
        };
        let portrait = self.engine.as_ref().and_then(|e| {
            e.snapshot()
                .canvases
                .iter()
                .find(|c| c.height > c.width)
                .map(|c| c.id)
        });
        let mut stream = source.stream.clone();
        stream.key.clear();
        stream.canvas = portrait.or(stream.canvas);
        let base = format!("{} Vertical", source.name);
        let taken = |n: &str| self.settings.destinations.iter().any(|d| d.name == n);
        let name = (1..)
            .map(|n| match n {
                1 => base.clone(),
                n => format!("{base} {n}"),
            })
            .find(|n| !taken(n))
            .unwrap_or(base);
        let enabled = source.enabled;
        self.settings
            .destinations
            .push(crate::settings::DestinationConfig {
                name: name.clone(),
                enabled,
                stream,
                youtube_feed: crate::settings::YouTubeFeed::Vertical,
                ..Default::default()
            });
        let index = self.settings.destinations.len() - 1;
        self.dest_selected = Some(index);
        if portrait.is_none() {
            self.toast(
                format!("Added {name}. Add a 9:16 canvas and pick it as its canvas"),
                false,
            );
        }
        if self.settings.youtube.is_some() {
            self.fill_from_account(index);
        } else if portrait.is_some() {
            self.toast(
                format!("Added {name}. Connect YouTube to fill in its stream key"),
                false,
            );
        }
    }

    fn tick_stream_fill(&mut self) {
        let mut done = Vec::new();
        self.stream_fill.retain(|(index, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((*index, r));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for (index, result) in done {
            self.apply_stream_fill(index, result);
        }
    }

    fn apply_stream_fill(&mut self, index: usize, result: StreamFill) {
        // The Go Live box asked for this key: show it there, ready to go live.
        if self.golive_signin == Some(index)
            && let Some(w) = self.window()
            && w.get_golive_open()
        {
            self.golive_signin = None;
            match &result {
                Ok((_, key)) => {
                    w.set_golive_key(key.trim().into());
                    w.set_golive_message_error(false);
                    w.set_golive_message(
                        "Signed in. Your stream key is filled in: click Go Live.".into(),
                    );
                }
                Err(e) => {
                    w.set_golive_message(e.as_str().into());
                    w.set_golive_message_error(true);
                }
            }
            if let Some(service) = Self::golive_service(&w) {
                let name = self.account_name(service);
                w.set_golive_signin_label(golive_signin_label(service, name.as_deref()).into());
            }
        }
        // The Go live window asked for this key: its section uses it and tries again.
        if let Some((config, i)) = self.details_key_wait
            && config == index
        {
            self.details_key_wait = None;
            if let (Ok((_, key)), Some(d)) = (&result, &mut self.details) {
                d.set_key(index, key);
                d.retry(i);
            }
            self.show_details();
        }
        match result {
            Ok((server, key)) => {
                let Some(d) = self.settings.destinations.get_mut(index) else {
                    return;
                };
                if let Some(server) = server.filter(|s| !s.trim().is_empty()) {
                    d.stream.server = server.trim().to_owned();
                }
                d.set_key(&key);
                let name = d.name.clone();
                self.settings.save(&self.paths.settings());
                self.refresh_settings_form();
                self.toast(
                    format!("Stream key for {name} filled in from your account"),
                    false,
                );
            }
            Err(e) => self.toast(e, true),
        }
    }

    /// While streaming to YouTube with YouTube connected: checks what YouTube does with the
    /// stream, shows it on the YouTube row, and says so when it changes.
    fn youtube_status(&mut self, rows: &mut [LiveRow]) {
        use crate::youtube::LiveState;
        // The YouTube destination being streamed to, if any (one is checked).
        let live = self
            .settings
            .destinations
            .iter()
            .zip(rows.iter())
            .position(|(d, row)| {
                d.stream.service == Service::YouTube && !d.is_vertical_feed() && row.state == 2
            });
        let wanted = live
            .filter(|_| self.settings.youtube.is_some())
            .map(|i| self.settings.destinations[i].stream.key.clone())
            .filter(|k| !k.is_empty());
        let Some(key) = wanted else {
            self.yt_watch = None;
            return;
        };
        if self.yt_watch.as_ref().is_none_or(|w| w.key != key) {
            self.yt_watch = Some(YouTubeWatch::start(
                self.youtube.clone(),
                key,
                self.yt_created.clone(),
            ));
        }
        let Some(watch) = &mut self.yt_watch else {
            return;
        };
        let mut changed = None;
        while let Ok(state) = watch.rx.try_recv() {
            if watch.state.as_ref() != Some(&state) {
                changed = Some(state.clone());
            }
            watch.seen_live |= matches!(state, LiveState::Live { .. });
            watch.state = Some(state);
        }
        let seen_live = watch.seen_live;
        let current = watch.state.clone();
        let note = match &changed {
            Some(LiveState::Live { broadcast }) => self.youtube_went_live(live, broadcast),
            _ => None,
        };
        if let (Some(i), Some(state)) = (live, &current)
            && let Some(row) = rows.get_mut(i)
            && !matches!(state, LiveState::Live { .. })
        {
            row.info = state.line().into();
            row.health = 2;
        }
        let Some(state) = changed else { return };
        match state {
            LiveState::Live { .. } => {
                self.toast(note.unwrap_or_else(|| "Live on YouTube".into()), false);
            }
            LiveState::Starting => {}
            LiveState::WaitingToStart { broadcast } => self.toast_with_action(
                "YouTube is getting your video, but the broadcast waits to be started (auto-start is off)"
                    .into(),
                false,
                "Start broadcast",
                ToastAction::StartYouTube(broadcast),
            ),
            LiveState::NoVideo => {}
            LiveState::NoBroadcast => self.toast(
                "YouTube has no broadcast for this stream key: open YouTube Studio → Go live".into(),
                true,
            ),
            LiveState::NotYourKey => self.toast(
                "The YouTube stream key isn't one of your channel's streams. Use Get stream key in Settings → Stream."
                    .into(),
                true,
            ),
            // Nothing is live on YouTube yet, so reconnecting with the right key loses nothing.
            LiveState::OtherKey(setup) if !seen_live => {
                if let Some(i) = live {
                    self.use_youtube_key(i, setup);
                }
            }
            LiveState::OtherKey(setup) => {
                if let Some(i) = live {
                    self.toast_with_action(
                        "Your YouTube broadcast now uses a different stream key".into(),
                        true,
                        "Use that key",
                        ToastAction::UseYouTubeKey(i, setup),
                    );
                }
            }
        }
    }

    /// Saves `setup` as destination `config`'s server and key, and reconnects it if it's live.
    fn use_youtube_key(&mut self, config: usize, setup: crate::youtube::StreamSetup) {
        let Some(d) = self.settings.destinations.get_mut(config) else {
            return;
        };
        d.stream.server = setup.server;
        d.set_key(&setup.key);
        let (name, dest) = (d.name.clone(), d.to_destination());
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
        if let (Some(engine), Some(stream)) = (&self.engine, &mut self.stream)
            && let Some(k) = self.stream_dests.iter().position(|d| d.config == config)
        {
            stream.restart_destination(engine, k, &dest);
            self.stream_dests[k] = LiveDest::new(config);
        }
        self.toast(
            format!("Your YouTube broadcast uses a different stream key: {name} switched to it"),
            false,
        );
    }

    /// Deletes the broadcast Clutch created when the stream ends before it went live, so it
    /// doesn't stay on the channel as an upcoming stream holding the stream key.
    fn drop_unused_broadcast(&mut self) {
        if let Some((id, _)) = self.yt_created.take() {
            self.delete_if_unused(id);
        }
    }

    /// YouTube went live on `broadcast` for destination `config`. When that isn't the broadcast
    /// Clutch created (YouTube Studio's own one on the same key can win), Clutch's one is deleted
    /// now and the share link points at the live one: the note to show, if so.
    fn youtube_went_live(&mut self, config: Option<usize>, broadcast: &str) -> Option<String> {
        let created = self.yt_created.take();
        if let Some(i) = config {
            let url = format!("https://www.youtube.com/watch?v={broadcast}");
            self.share_youtube.insert(i, url);
        }
        let (id, _) = created.filter(|(id, _)| id != broadcast)?;
        tracing::info!(%id, live = %broadcast, "YouTube went live on another broadcast");
        self.delete_if_unused(id);
        Some(
            "Live on YouTube, on YouTube Studio's broadcast instead of the one Clutch made: \
             Clutch removed its unused one, and your share link points at the live one"
                .into(),
        )
    }

    /// Deletes broadcast `id` in the background if YouTube says it never went live.
    fn delete_if_unused(&self, id: String) {
        let youtube = self.youtube.clone();
        let _ = std::thread::Builder::new()
            .name("estream-youtube-delete".into())
            .spawn(move || {
                // Only if YouTube says it never went live: a short stream's recording stays.
                match youtube.delete_if_never_live(&id) {
                    Ok(true) => tracing::info!(%id, "deleted the unused YouTube broadcast"),
                    Ok(false) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "couldn't delete the unused YouTube broadcast");
                    }
                }
            });
    }

    /// Starts a YouTube broadcast that waits for it (from the toast's button).
    fn start_youtube_broadcast(&mut self, broadcast: String) {
        let youtube = self.youtube.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("estream-youtube-start".into())
            .spawn(move || {
                let _ = tx.send(youtube.start_broadcast(&broadcast));
            });
        self.yt_start = Some(rx);
        self.toast("Starting your YouTube broadcast…".into(), false);
    }

    fn tick_youtube_start(&mut self) {
        let Some(rx) = &self.yt_start else { return };
        match rx.try_recv() {
            Ok(Ok(())) => {
                self.yt_start = None;
                self.toast("YouTube is starting your broadcast".into(), false);
            }
            Ok(Err(e)) => {
                self.yt_start = None;
                self.toast(e, true);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.yt_start = None,
        }
    }

    // ---- Kick account ----

    /// Starts connecting Kick. Kick's sign-in opens in the default browser, which hands the
    /// result back to Clutch. `copy`: copy the link instead, for another browser.
    fn kick_connect(&mut self, copy: bool) {
        match crate::kick::Connecting::start() {
            Ok(connecting) => {
                self.signin_link(connecting.url(), copy);
                self.kick_connect = Some(connecting);
            }
            Err(e) => self.toast(e, true),
        }
        self.refresh_settings_form();
    }

    fn kick_disconnect(&mut self) {
        self.kick_connect = None;
        self.kick.set(None);
        self.settings.kick = None;
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    /// Follows a sign-in in progress, and saves tokens a reply renewed.
    fn tick_kick(&mut self) {
        use crate::kick::Connect;
        if let Some(account) = self.kick.take_change() {
            if account.is_none() {
                self.toast(
                    "Your Kick sign-in expired. Connect again in Settings → Stream.".into(),
                    true,
                );
            }
            self.settings.kick = account;
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
        }
        let Some(connecting) = &self.kick_connect else {
            return;
        };
        match connecting.state() {
            Connect::Waiting => {}
            Connect::Done(account) => {
                self.kick_connect = None;
                self.toast(format!("Connected to Kick as {}", account.name), false);
                // Kick destinations without a channel use the connected one.
                for d in &mut self.settings.destinations {
                    if d.stream.service == Service::Kick && d.channel.trim().is_empty() {
                        d.channel = account.name.clone();
                    }
                }
                self.kick.set(Some(account.clone()));
                self.channel.refresh();
                self.settings.kick = Some(account);
                self.settings.save(&self.paths.settings());
                self.refresh_settings_form();
                self.fill_empty_keys(Service::Kick);
            }
            Connect::Failed(e) => {
                self.kick_connect = None;
                self.toast(e, true);
                self.refresh_settings_form();
            }
        }
    }

    // ---- Rumble account ----

    /// Checks the pasted Live Stream API link with Rumble in the background
    /// ([`Self::tick_rumble`] saves it when it works).
    fn rumble_connect(&mut self) {
        let link = match crate::rumble::check_link(&self.rumble_link) {
            Ok(link) => link,
            Err(e) => return self.toast(e, true),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("estream-rumble-connect".into())
            .spawn(move || {
                let _ = tx.send(crate::rumble::connect(&link));
            });
        self.rumble_connect = Some(rx);
        self.refresh_settings_form();
    }

    fn rumble_disconnect(&mut self) {
        self.rumble_connect = None;
        self.rumble.set(None);
        self.settings.rumble = None;
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    fn tick_rumble(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.rumble_connect else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Couldn't check the Rumble link".into()),
        };
        self.rumble_connect = None;
        match result {
            Ok(account) => {
                self.rumble_link.clear();
                self.toast("Connected to Rumble".into(), false);
                self.rumble.set(Some(account.clone()));
                self.settings.rumble = Some(account);
                self.settings.save(&self.paths.settings());
                self.channel.refresh();
                self.viewers.refresh();
            }
            Err(e) => self.toast(e, true),
        }
        self.refresh_settings_form();
    }

    /// Notices a stream Clutch sends that Rumble doesn't show (a static key without a template,
    /// for example): said once, and kept on the destination's row.
    fn check_rumble_shows(&mut self, rows: &mut [LiveRow]) {
        let sending: Vec<usize> = self
            .settings
            .destinations
            .iter()
            .zip(rows.iter())
            .enumerate()
            .filter(|(_, (d, row))| d.stream.service == Service::Rumble && row.state == 2)
            .map(|(i, _)| i)
            .collect();
        if sending.is_empty() {
            self.rumble_sending = None;
            return;
        }
        let (since, told) = *self
            .rumble_sending
            .get_or_insert_with(|| (Instant::now(), false));
        if !crate::rumble::not_showing(since, self.viewers.rumble_live()) {
            return;
        }
        for i in sending {
            rows[i].health = 2;
            rows[i].info = format!("Not showing on Rumble · {}", rows[i].info).into();
        }
        if !told {
            self.rumble_sending = Some((since, true));
            tracing::warn!("Rumble shows no live stream a minute after sending started");
            self.toast(
                "Clutch is sending to Rumble, but Rumble shows no live stream, so viewers may not \
                 see it. Check that your static key has a live stream template on Rumble."
                    .into(),
                true,
            );
        }
    }

    /// Says that Rumble holds an ended stream open for a while: going live again within that time
    /// continues it, so a finished one is best ended on Rumble too.
    fn rumble_ended(&mut self) {
        self.toast_with_action(
            "Stream ended. If you're done, end it on Rumble too: going live again soon continues it."
                .into(),
            false,
            "Open Rumble",
            ToastAction::OpenUrl(crate::rumble::STREAMS_PAGE.to_owned()),
        );
    }

    // ---- Connected accounts (Settings → Stream) ----

    fn selected_service(&self) -> Option<Service> {
        self.dest_selected
            .and_then(|i| self.settings.destinations.get(i))
            .map(|d| d.stream.service)
    }

    /// The selected destination's account row: `(kind, connected name, connecting, code)`.
    fn account_fields(&self) -> (&'static str, String, bool, String) {
        match self.selected_service() {
            Some(Service::Twitch) => (
                "twitch",
                self.settings
                    .twitch
                    .as_ref()
                    .map(|a| a.login.clone())
                    .unwrap_or_default(),
                self.twitch_connect.is_some(),
                match self.twitch_connect.as_ref().map(|(c, _)| c.state()) {
                    Some(crate::twitch::Connect::Code { code, .. }) => code,
                    _ => String::new(),
                },
            ),
            Some(Service::YouTube) => (
                "youtube",
                self.settings
                    .youtube
                    .as_ref()
                    .map(|a| a.channel.clone())
                    .unwrap_or_default(),
                self.youtube_connect.is_some(),
                String::new(),
            ),
            Some(Service::Kick) => (
                "kick",
                self.settings
                    .kick
                    .as_ref()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                self.kick_connect.is_some(),
                String::new(),
            ),
            Some(Service::Rumble) => (
                "rumble",
                self.settings.rumble.as_ref().map_or(String::new(), |a| {
                    if a.name.is_empty() {
                        "Rumble".into()
                    } else {
                        a.name.clone()
                    }
                }),
                self.rumble_connect.is_some(),
                String::new(),
            ),
            _ => ("", String::new(), false, String::new()),
        }
    }

    /// Connect, disconnect, cancel, reopen the page or copy its link, for the selected
    /// destination's platform. `copy` before connecting starts the sign-in without a browser.
    fn account_action(&mut self, action: &str) {
        let copy = action == "copy";
        match (self.selected_service(), action) {
            (Some(Service::Twitch), "connect") => self.twitch_connect(),
            (Some(Service::Twitch), "disconnect") => self.twitch_disconnect(),
            (Some(Service::Twitch), "cancel") => self.twitch_cancel(),
            (Some(Service::Twitch), "open") => self.twitch_open(),
            (Some(Service::Twitch), "copy") => {
                if let Some((c, _)) = &self.twitch_connect
                    && let crate::twitch::Connect::Code { uri, .. } = c.state()
                {
                    self.signin_link(&uri, true);
                }
            }
            (Some(Service::YouTube), "connect") => self.youtube_connect(false),
            (Some(Service::YouTube), "disconnect") => self.youtube_disconnect(),
            (Some(Service::YouTube), "cancel") => {
                self.youtube_connect = None;
                self.refresh_settings_form();
            }
            (Some(Service::YouTube), "open" | "copy") => {
                match self.youtube_connect.as_ref().map(|c| c.url().to_owned()) {
                    Some(url) => self.signin_link(&url, copy),
                    None if copy => self.youtube_connect(true),
                    None => {}
                }
            }
            (Some(_), "fill") => self.account_fill(),
            (Some(Service::Rumble), "connect") => self.rumble_connect(),
            (Some(Service::Rumble), "disconnect") => self.rumble_disconnect(),
            (Some(Service::Kick), "connect") => self.kick_connect(false),
            (Some(Service::Kick), "disconnect") => self.kick_disconnect(),
            (Some(Service::Kick), "cancel") => {
                self.kick_connect = None;
                self.refresh_settings_form();
            }
            (Some(Service::Kick), "open" | "copy") => {
                match self.kick_connect.as_ref().map(|c| c.url().to_owned()) {
                    Some(url) => self.signin_link(&url, copy),
                    None if copy => self.kick_connect(true),
                    None => {}
                }
            }
            _ => {}
        }
    }

    // ---- Setups (scene collections) ----

    /// Setup names in the scenes folder (and the open one), sorted.
    fn setup_list(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.paths.scenes())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let stem = name.strip_suffix(".json")?;
                (!stem.ends_with(".recovery") && !stem.ends_with(".broken"))
                    .then(|| stem.to_owned())
            })
            .collect();
        let current = self.collection_name();
        if !names.contains(&current) {
            names.push(current);
        }
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn refresh_setups(&self) {
        let Some(w) = self.window() else { return };
        let list = self.setup_list();
        let current = self.collection_name();
        w.set_setup_index(
            list.iter()
                .position(|n| *n == current)
                .map_or(-1, |i| i as i32),
        );
        w.set_setups(ModelRc::new(VecModel::from(
            list.into_iter().map(SharedString::from).collect::<Vec<_>>(),
        )));
    }

    fn setup_path(&self, name: &str) -> PathBuf {
        self.paths.scenes().join(format!("{name}.json"))
    }

    /// Why setups can't be switched right now, if they can't.
    fn setup_busy(&self) -> Option<&'static str> {
        if self.stream.is_some() || self.recording_any() {
            Some("Stop streaming and recording before you switch setups")
        } else if self.replay.is_some() {
            Some("Stop the replay buffer before you switch setups")
        } else {
            None
        }
    }

    /// Saves the open setup (before switching away from it).
    fn save_setup(&mut self) -> bool {
        let Some(engine) = &self.engine else {
            return true;
        };
        match engine.save() {
            Ok(_) => {
                self.dirty = false;
                true
            }
            Err(e) => {
                self.toast(
                    format!("Couldn't save “{}”: {e}", self.collection_name()),
                    true,
                );
                false
            }
        }
    }

    /// Opens another setup, saving the open one first.
    fn switch_setup(&mut self, path: PathBuf, save: bool) {
        if path == self.collection {
            return;
        }
        if let Some(why) = self.setup_busy() {
            self.toast(why.into(), true);
            return;
        }
        if save && !self.save_setup() {
            return;
        }
        // Row marks in the macro editor belong to a macro of this setup.
        self.step_target = None;
        self.step_armed = None;
        self.collection = path;
        self.open_collection();
    }

    pub fn setup_pick(&mut self, index: i32) {
        let Some(name) = self.setup_list().get(index.max(0) as usize).cloned() else {
            return;
        };
        let path = self.setup_path(&name);
        self.switch_setup(path, true);
    }

    /// A setup menu item: "new", "rename", "duplicate" or "delete".
    pub fn setup_action(&mut self, id: &str) {
        let Some(w) = self.window() else { return };
        match id {
            "new" | "delete" if self.setup_busy().is_some() => {
                self.toast(self.setup_busy().unwrap_or_default().into(), true);
            }
            "new" | "rename" | "delete" => {
                if id == "delete" && self.setup_list().len() < 2 {
                    return;
                }
                w.set_setup_dialog_name(if id == "rename" {
                    self.collection_name().into()
                } else {
                    "".into()
                });
                w.set_setup_dialog_error("".into());
                w.set_setup_dialog(id.into());
            }
            "duplicate" => self.duplicate_setup(),
            "import-obs" => self.open_obs_import(),
            _ => {}
        }
    }

    pub fn setup_cancel(&mut self) {
        if let Some(w) = self.window() {
            w.set_setup_dialog("".into());
        }
    }

    /// The setup dialog's button: name a new setup, rename, or delete.
    pub fn setup_confirm(&mut self, name: &str) {
        let Some(w) = self.window() else { return };
        let mode = w.get_setup_dialog().to_string();
        let result = match mode.as_str() {
            "new" => self.new_setup(name),
            "rename" => self.rename_setup(name),
            "delete" => self.delete_setup(),
            _ => Ok(()),
        };
        match result {
            Ok(()) => w.set_setup_dialog("".into()),
            Err(e) => w.set_setup_dialog_error(e.into()),
        }
    }

    /// Checks a setup name: not empty, usable as a file name, not taken.
    fn check_setup_name(&self, name: &str) -> Result<String, String> {
        check_setup_name(name, &self.setup_list())
    }

    fn new_setup(&mut self, name: &str) -> Result<(), String> {
        let name = self.check_setup_name(name)?;
        if !self.save_setup() {
            return Err("Couldn't save the open setup".into());
        }
        self.previous_setup = Some(self.collection.clone());
        self.collection = self.setup_path(&name);
        if let Some(w) = self.window() {
            w.set_wizard_setup_name(name.into());
        }
        // The setup's file doesn't exist yet, so this shows the first-run flow.
        self.open_collection();
        Ok(())
    }

    fn rename_setup(&mut self, name: &str) -> Result<(), String> {
        let current = self.collection_name();
        if name.trim() == current {
            return Ok(());
        }
        // Changing only the letter case is a rename of the same setup.
        let others: Vec<String> = self
            .setup_list()
            .into_iter()
            .filter(|n| *n != current)
            .collect();
        let name = check_setup_name(name, &others)?;
        let old = self.collection.clone();
        let new = self.setup_path(&name);
        match &self.engine {
            Some(engine) => {
                engine.save_as(new.clone()).map_err(|e| e.to_string())?;
                if !old.as_os_str().eq_ignore_ascii_case(new.as_os_str()) {
                    let _ = std::fs::remove_file(&old);
                }
            }
            None => std::fs::rename(&old, &new).map_err(|e| e.to_string())?,
        }
        let _ = std::fs::remove_file(persist::recovery_path(&old));
        self.collection = new;
        self.settings.last_collection = Some(self.collection.clone());
        // Its stream details go with it.
        self.settings
            .rename_setup_details(&current, &self.collection_name());
        self.settings.save(&self.paths.settings());
        self.dirty = false;
        if let Some(w) = self.window() {
            w.set_collection_name(self.collection_name().into());
            w.set_window_title(format!("Clutch — {}", self.collection_name()).into());
        }
        self.refresh_setups();
        self.refresh();
        Ok(())
    }

    fn duplicate_setup(&mut self) {
        if let Some(why) = self.setup_busy() {
            self.toast(why.into(), true);
            return;
        }
        if !self.save_setup() {
            return;
        }
        let list = self.setup_list();
        let base = format!("{} copy", self.collection_name());
        let name = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base} {n}")
                }
            })
            .find(|n| !list.iter().any(|l| l.eq_ignore_ascii_case(n)))
            .unwrap_or(base);
        let path = self.setup_path(&name);
        if let Err(e) = std::fs::copy(&self.collection, &path) {
            self.toast(format!("Couldn't duplicate the setup: {e}"), true);
            return;
        }
        self.switch_setup(path, false);
        self.toast(format!("Duplicated as “{name}”"), false);
    }

    // ---- Import from OBS ----

    /// Opens Import from OBS with the collections and profiles found on this PC.
    pub fn open_obs_import(&mut self) {
        if self.stream.is_some() || self.recording_any() || self.replay.is_some() {
            self.toast(
                "Stop streaming, recording and the replay buffer before you import".into(),
                true,
            );
            return;
        }
        let data = estream_project::import::obs::find();
        let collections = data
            .as_ref()
            .map(|d| d.collections.clone())
            .unwrap_or_default();
        self.obs_import = Some(ObsImportState {
            data,
            collections,
            collection: 0,
            profile: 0,
            key: false,
            error: String::new(),
            report: None,
        });
        self.refresh_obs_import();
    }

    fn refresh_obs_import(&self) {
        let Some(w) = self.window() else { return };
        let Some(st) = &self.obs_import else {
            w.set_obs_import(ObsImportForm::default());
            return;
        };
        let strings = |v: Vec<String>| {
            ModelRc::new(VecModel::from(
                v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
            ))
        };
        if let Some((name, report)) = &st.report {
            let line = |n: &estream_project::import::Note| format!("{}: {}", n.what, n.reason);
            w.set_obs_import(ObsImportForm {
                stage: "report".into(),
                title: format!("Imported “{name}”").into(),
                imported: strings(report.imported.clone()),
                changed: strings(report.changed.iter().map(line).collect()),
                skipped: strings(report.skipped.iter().map(line).collect()),
                ..Default::default()
            });
            return;
        }
        let found = match &st.data {
            Some(d) => format!("Found in {}", d.root.display()),
            None if st.collections.is_empty() => {
                "No OBS settings were found on this PC. Choose an exported scene collection instead."
                    .to_owned()
            }
            None => String::new(),
        };
        let profiles: Vec<(String, PathBuf)> = st
            .data
            .as_ref()
            .map(|d| d.profiles.clone())
            .unwrap_or_default();
        let mut profile_names = vec!["Don't import settings".to_owned()];
        profile_names.extend(profiles.iter().map(|(n, _)| n.clone()));
        let has_key = st
            .profile
            .checked_sub(1)
            .and_then(|i| profiles.get(i))
            .and_then(|(_, dir)| estream_project::import::obs::read_profile(dir).ok())
            .and_then(|p| p.stream)
            .is_some_and(|s| !s.key.is_empty());
        w.set_obs_import(ObsImportForm {
            stage: "form".into(),
            found: found.into(),
            collections: strings(st.collections.iter().map(|(n, _)| n.clone()).collect()),
            collection: st.collection as i32,
            profiles: strings(profile_names),
            profile: st.profile as i32,
            has_key,
            key: st.key,
            error: st.error.clone().into(),
            ..Default::default()
        });
    }

    /// A button or choice in Import from OBS.
    pub fn obs_import_act(&mut self, what: &str, value: i32) {
        let i = value.max(0) as usize;
        match what {
            "open" => return self.open_obs_import(),
            "close" => self.obs_import = None,
            "import" => self.run_obs_import(),
            "file" => {
                let Some(path) = crate::file_dialog::new()
                    .set_title("Choose an OBS scene collection")
                    .add_filter("Scene collection", &["json"])
                    .pick_file()
                else {
                    return;
                };
                if let Some(st) = &mut self.obs_import {
                    let name = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                        .and_then(|v| v.get("name")?.as_str().map(str::to_owned))
                        .unwrap_or_else(|| {
                            path.file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        });
                    st.collections.push((name, path));
                    st.collection = st.collections.len() - 1;
                    st.error.clear();
                }
            }
            _ => {
                if let Some(st) = &mut self.obs_import {
                    match what {
                        "collection" => {
                            st.collection = i.min(st.collections.len().saturating_sub(1))
                        }
                        "profile" => {
                            st.profile = i;
                            st.key = false;
                        }
                        "key" => st.key = value == 1,
                        _ => {}
                    }
                }
            }
        }
        self.refresh_obs_import();
    }

    /// Imports the chosen collection as a new setup (and the profile's settings), then shows
    /// the report.
    fn run_obs_import(&mut self) {
        use estream_project::import::obs;
        let Some(st) = &self.obs_import else { return };
        let fail = |a: &mut Self, e: String| {
            if let Some(st) = &mut a.obs_import {
                st.error = e;
            }
        };
        if self.setup_busy().is_some() {
            return fail(
                self,
                "Stop streaming, recording and the replay buffer before you import".into(),
            );
        }
        let Some((name, path)) = st.collections.get(st.collection).cloned() else {
            return;
        };
        let key = st.key;
        let profile = st
            .profile
            .checked_sub(1)
            .and_then(|i| st.data.as_ref()?.profiles.get(i).cloned());
        let websocket = st.data.as_ref().and_then(|d| d.websocket);
        let json = match std::fs::read_to_string(&path) {
            Ok(j) => j,
            Err(e) => return fail(self, format!("Couldn't read {}: {e}", path.display())),
        };
        let profile = match profile.map(|(_, dir)| obs::read_profile(&dir)).transpose() {
            Ok(p) => p,
            Err(e) => return fail(self, e.to_string()),
        };
        // The profile's canvas, else the open setup's main one.
        let canvas = profile.as_ref().and_then(|p| p.canvas).or_else(|| {
            let snapshot = self.engine.as_ref()?.snapshot();
            let c = snapshot.canvases.first()?;
            Some((c.width, c.height, c.fps))
        });
        let canvas = canvas.unwrap_or((1920, 1080, Rational::fps(60)));
        let devices = crate::obs_import::devices();
        let (project, mut report) = match obs::import_collection(&json, canvas, &devices) {
            Ok(r) => r,
            Err(e) => return fail(self, e.to_string()),
        };
        let setup = crate::obs_import::setup_name(&name, &self.setup_list());
        if !self.save_setup() {
            return fail(self, "Couldn't save the open setup".into());
        }
        let target = self.setup_path(&setup);
        if let Err(e) = persist::save(&target, &project) {
            return fail(self, format!("Couldn't save “{setup}”: {e}"));
        }
        let fps = canvas.2.as_f64();
        report.imported.insert(
            0,
            format!(
                "Canvas {} × {} at {} fps",
                canvas.0,
                canvas.1,
                if fps.fract().abs() < 0.01 {
                    format!("{fps:.0}")
                } else {
                    format!("{fps:.2}")
                }
            ),
        );
        if let Some(p) = &profile {
            let available = |c| {
                estream_media::encode::available(c)
                    .into_iter()
                    .map(|e| e.name)
                    .collect::<Vec<_>>()
            };
            crate::obs_import::apply_profile(&mut self.settings, p, key, &available, &mut report);
            if let Some((on, port)) = websocket
                && !self.settings.remote.enabled
            {
                self.settings.remote.port = port;
                if on {
                    report.changed(
                        "Remote control (obs-websocket)",
                        format!(
                            "port {port} is set; turn it on and set a password in Settings → Remote control"
                        ),
                    );
                }
            }
            self.settings.save(&self.paths.settings());
        }
        tracing::info!(
            setup = %setup,
            changed = report.changed.len(),
            skipped = report.skipped.len(),
            "imported from OBS"
        );
        // Started from the first-run wizard: the import replaces the setup it was making.
        self.previous_setup = None;
        if let Some(w) = self.window() {
            w.set_wizard_setup_name("".into());
        }
        self.switch_setup(target, false);
        if let Some(st) = &mut self.obs_import {
            st.report = Some((setup, report));
        }
    }

    fn delete_setup(&mut self) -> Result<(), String> {
        if let Some(why) = self.setup_busy() {
            return Err(why.into());
        }
        let current = self.collection_name();
        let Some(next) = self.setup_list().into_iter().find(|n| *n != current) else {
            return Err("Clutch needs at least one setup".into());
        };
        let old = self.collection.clone();
        let next = self.setup_path(&next);
        self.switch_setup(next, false);
        if self.collection == old {
            return Err("Couldn't open another setup".into());
        }
        for path in [old.clone(), persist::recovery_path(&old)] {
            if path.exists() {
                crate::shell::trash(&path).map_err(|e| e.to_string())?;
            }
        }
        self.settings.remove_setup_details(&current);
        self.settings.save(&self.paths.settings());
        self.refresh_setups();
        self.toast(
            format!("Deleted “{current}” (it's in the {})", crate::shell::TRASH),
            false,
        );
        Ok(())
    }

    /// What the first run can use: primary screen, first webcam, default mic, encoder.
    fn detect_devices(&self) -> presets::Detected {
        let monitors = estream_capture::devices::displays();
        let monitor = monitors
            .iter()
            .enumerate()
            .find(|(_, m)| m.primary)
            .or_else(|| monitors.iter().enumerate().next())
            .map(|(i, m)| {
                (
                    m.id.clone(),
                    format!("Display {} ({} × {})", i + 1, m.width, m.height),
                )
            });
        let camera = estream_capture::devices::cameras()
            .into_iter()
            .next()
            .map(|c| (c.id, c.name));
        let mic = estream_engine::audio_engine::devices::devices(
            estream_engine::audio_engine::devices::Direction::Input,
        )
        .into_iter()
        .find(|d| d.is_default)
        .map(|d| d.name);
        let encoder = match self.gpu.info.vendor {
            0x10de => "NVIDIA NVENC (hardware, light on your PC)",
            0x1002 | 0x1022 => "AMD AMF (hardware, light on your PC)",
            0x8086 => "Intel Quick Sync (hardware, light on your PC)",
            _ => "Software (uses the CPU)",
        };
        presets::Detected {
            monitor,
            camera,
            mic,
            encoder: encoder.into(),
        }
    }

    /// The wizard's purpose changed: show what will be set up and its default resolution.
    pub fn wizard_purpose_changed(&mut self, index: i32) {
        let Some(w) = self.window() else { return };
        let purpose = presets::Purpose::ALL
            .get(index.max(0) as usize)
            .copied()
            .unwrap_or(presets::Purpose::Gaming);
        self.wizard_show_summary(purpose);
        if let Some(i) = PRESETS.iter().position(|p| *p == purpose.preset()) {
            w.set_wizard_current(i as i32);
        }
    }

    /// A wizard line's checkbox was clicked: include or leave out that part.
    pub fn wizard_toggled(&mut self, key: &str) {
        let Some(w) = self.window() else { return };
        let Some(part) = presets::Part::from_key(key) else {
            return;
        };
        let purpose = presets::Purpose::ALL
            .get(w.get_wizard_purpose().max(0) as usize)
            .copied()
            .unwrap_or(presets::Purpose::Gaming);
        self.wizard_choices.toggle(part, purpose);
        self.wizard_show_summary(purpose);
    }

    fn wizard_show_summary(&self, purpose: presets::Purpose) {
        let Some(w) = self.window() else { return };
        let detected = self.wizard_detected.clone().unwrap_or_default();
        let mut lines = vec![presets::Line::fixed(format!(
            "Canvas: {}",
            purpose.preset().label
        ))];
        lines.extend(presets::summary(purpose, &detected, &self.wizard_choices));
        w.set_wizard_summary(ModelRc::new(VecModel::from(
            lines
                .into_iter()
                .map(|l| SetupLine {
                    text: l.text.into(),
                    key: l.part.map_or("", presets::Part::key).into(),
                    on: l.on,
                })
                .collect::<Vec<_>>(),
        )));
    }

    /// Creates the first scene collection for the chosen purpose.
    pub fn wizard_create(&mut self) {
        let Some(w) = self.window() else { return };
        let purpose = presets::Purpose::ALL
            .get(w.get_wizard_purpose().max(0) as usize)
            .copied()
            .unwrap_or(presets::Purpose::Gaming);
        let preset = if w.get_wizard_custom() {
            PRESETS
                .get(w.get_wizard_current().max(0) as usize)
                .copied()
                .unwrap_or_else(|| purpose.preset())
        } else {
            purpose.preset()
        };
        let detected = self
            .wizard_detected
            .take()
            .unwrap_or_else(|| self.detect_devices());
        let project = presets::build_project(purpose, preset, &detected, &self.wizard_choices);
        self.finish_wizard(project);
    }

    /// Saves and opens the setup the wizard made (from a purpose or a template).
    fn finish_wizard(&mut self, project: Project) {
        let Some(w) = self.window() else { return };
        if let Err(e) = persist::save(&self.collection, &project) {
            self.toast(format!("Couldn't create the setup: {e}"), true);
            return;
        }
        // The very first setup (not "New setup…") also gets the profile that suits this PC.
        let first_run = self.previous_setup.is_none();
        self.start(project);
        if first_run {
            self.optimize_quietly();
        }
        self.previous_setup = None;
        w.set_wizard_setup_name("".into());
        self.toast(
            "You're all set. Click Go Live or Record when you're ready.".into(),
            false,
        );
        // A new user: offer the tour (people updating never see the first-run wizard).
        if first_run && !self.settings.tour_done {
            self.tour = Some(crate::tour::State::Offer);
            self.tour_show();
        }
    }

    /// A new setup's project made from a template: the devices the wizard finds for
    /// `purpose` (scenes left to the template), on `preset`'s canvas, plus a vertical one when
    /// `both`. `choices` says whether the webcam is wanted: without it the template's
    /// no-camera layout is used.
    fn template_project(
        &mut self,
        template: &crate::templates::Template,
        purpose: presets::Purpose,
        preset: presets::CanvasPreset,
        both: bool,
        choices: &presets::Choices,
        values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<Project, String> {
        let detected = self
            .wizard_detected
            .take()
            .unwrap_or_else(|| self.detect_devices());
        let camera = choices.includes(presets::Part::Webcam, purpose);
        let base = presets::build_project(purpose, preset, &detected, choices);
        crate::templates::new_setup(base, both, template, camera, values)
    }

    /// The template picker: "open-add" (to the open setup), "open-wizard" (as the new
    /// setup), "pick", "canvas", "layout", "camera", "apply" or "close".
    pub fn template_act(&mut self, what: &str, index: i32) {
        let Some(w) = self.window() else { return };
        let mut form = w.get_template_form();
        match what {
            "open-add" | "open-wizard" => {
                let snapshot = self.engine.as_ref().map(|e| e.snapshot());
                if what == "open-add" && snapshot.is_none() {
                    return;
                }
                // A variable's value as the dialog's text (a list one item per line).
                let text = |name: &str| {
                    let value = snapshot
                        .as_ref()
                        .and_then(|p| estream_project::variables::named(&p.variables, name))
                        .map(|v| v.value.to_page());
                    match value {
                        Some(serde_json::Value::String(s)) => s,
                        Some(serde_json::Value::Array(items)) => items
                            .iter()
                            .filter_map(|i| i.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    }
                };
                if what == "open-add" {
                    w.set_template_channel(text("channel").into());
                    w.set_template_topic(text("topic").into());
                    w.set_template_game(text("game").into());
                    w.set_template_accent(text("accent").into());
                    w.set_template_logo(text("logo").into());
                    w.set_template_lines(text("lines").into());
                    w.set_template_socials(text("socials").into());
                    w.set_template_next_stream(text("next_stream").into());
                }
                let mut canvases = vec![SharedString::from("Every canvas")];
                canvases.extend(
                    snapshot
                        .iter()
                        .flat_map(|p| p.canvases.iter())
                        .map(|c| SharedString::from(format!("{} only", c.name))),
                );
                let vertical = presets::Purpose::ALL
                    .get(w.get_wizard_purpose().max(0) as usize)
                    .is_some_and(|p| *p == presets::Purpose::Vertical);
                form = TemplateForm {
                    mode: if what == "open-add" { "add" } else { "wizard" }.into(),
                    templates: ModelRc::new(VecModel::from(
                        crate::templates::all()
                            .iter()
                            .map(template_card)
                            .collect::<Vec<_>>(),
                    )),
                    picked: form.picked.max(0),
                    canvases: ModelRc::new(VecModel::from(canvases)),
                    canvas: 0,
                    layout: i32::from(vertical),
                    // "No camera" up front when the open setup has none.
                    camera: i32::from(snapshot.as_ref().is_some_and(|p| {
                        what == "open-add" && !p.sources.iter().any(|s| s.kind == "camera")
                    })),
                    error: "".into(),
                };
            }
            "pick" => form.picked = index,
            "canvas" => form.canvas = index,
            "layout" => form.layout = index,
            "camera" => form.camera = index,
            "logo" => {
                if let Some(path) = crate::file_dialog::new()
                    .set_title("Choose a logo")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "gif", "svg"])
                    .pick_file()
                {
                    w.set_template_logo(path.to_string_lossy().into_owned().into());
                }
                return;
            }
            "close" => form.mode = "".into(),
            "apply" => {
                form.error = match self.template_apply(&form) {
                    Ok(()) => {
                        form.mode = "".into();
                        "".into()
                    }
                    Err(e) => e.into(),
                };
            }
            _ => return,
        }
        w.set_template_form(form);
    }

    /// Copies the pages of the templates this setup uses to a folder the user picks, and
    /// points their sources there (bindings kept), so the HTML can be edited. One undo step.
    fn copy_template_pages(&mut self) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let mut ids: Vec<String> = snapshot
            .sources
            .iter()
            .filter_map(|s| crate::templates::of_source(s).map(|(id, _)| id))
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            self.toast(
                "This setup has no template pages yet. Add some with Templates in the scene strip."
                    .into(),
                false,
            );
            return;
        }
        let Some(folder) = crate::file_dialog::new()
            .set_title("Folder for the template pages")
            .pick_folder()
        else {
            return;
        };
        let mut commands = Vec::new();
        for id in &ids {
            let name = crate::templates::find(id).map_or_else(|| id.clone(), |t| t.name);
            let dest = folder.join(format!("{name} template"));
            if let Err(e) = crate::templates::copy_for_editing(id, &dest) {
                self.toast(format!("Couldn't copy the {name} pages: {e}"), true);
                return;
            }
            for s in &snapshot.sources {
                let Some((sid, page)) = crate::templates::of_source(s) else {
                    continue;
                };
                if sid != *id {
                    continue;
                }
                let mut settings = s.settings.clone();
                settings["file"] =
                    serde_json::json!(dest.join(&page).join("index.html").to_string_lossy());
                commands.push(Command::SetSourceSettings {
                    source: s.id,
                    settings,
                });
            }
        }
        if self.exec(Command::Batch { commands }) {
            self.toast(
                format!(
                    "Copied to {}. The scenes now show the copies: edit them there",
                    folder.display()
                ),
                false,
            );
        }
    }

    fn template_apply(&mut self, form: &TemplateForm) -> Result<(), String> {
        let Some(w) = self.window() else {
            return Ok(());
        };
        let all = crate::templates::all();
        let t = all
            .get(form.picked.max(0) as usize)
            .ok_or("Pick a template")?;
        let mut values = serde_json::Map::new();
        for (name, value) in [
            ("channel", w.get_template_channel()),
            ("topic", w.get_template_topic()),
            ("game", w.get_template_game()),
            ("accent", w.get_template_accent()),
            ("logo", w.get_template_logo()),
            ("next_stream", w.get_template_next_stream()),
        ] {
            let value = value.trim();
            if !value.is_empty() {
                values.insert(name.into(), serde_json::json!(value));
            }
        }
        for (name, value) in [
            ("lines", w.get_template_lines()),
            ("socials", w.get_template_socials()),
        ] {
            let items: Vec<&str> = value
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if !items.is_empty() {
                values.insert(name.into(), serde_json::json!(items));
            }
        }
        if form.mode == "wizard" {
            let purpose = presets::Purpose::ALL
                .get(w.get_wizard_purpose().max(0) as usize)
                .copied()
                .unwrap_or(presets::Purpose::Gaming);
            let vertical_only = form.layout == 1;
            let wide = form.layout == 3;
            let custom = PRESETS
                .get(w.get_wizard_current().max(0) as usize)
                .copied()
                .filter(|_| w.get_wizard_custom());
            let fits = |p: &presets::CanvasPreset| {
                (p.height > p.width) == vertical_only && presets::is_wide(p.width, p.height) == wide
            };
            let preset = custom
                .filter(fits)
                .or_else(|| Some(purpose.preset()).filter(fits))
                .unwrap_or_else(|| {
                    if wide {
                        presets::ultrawide()
                    } else if vertical_only {
                        presets::Purpose::Vertical.preset()
                    } else {
                        presets::Purpose::Gaming.preset()
                    }
                });
            // Every template has a spot for the camera: use the webcam when there is one,
            // unless the look is wanted without a camera.
            let mut choices = self.wizard_choices;
            choices.set(presets::Part::Webcam, form.camera == 0);
            let project =
                self.template_project(t, purpose, preset, form.layout == 2, &choices, &values)?;
            self.finish_wizard(project);
            return Ok(());
        }
        let snapshot = self.engine.as_ref().ok_or("No setup is open")?.snapshot();
        let canvases: Vec<CanvasId> = match form.canvas {
            i if i <= 0 => snapshot.canvases.iter().map(|c| c.id).collect(),
            i => snapshot
                .canvases
                .get(i as usize - 1)
                .map(|c| vec![c.id])
                .ok_or("That canvas is gone")?,
        };
        let options = crate::templates::Options {
            camera: form.camera == 0,
            ..Default::default()
        };
        let command = crate::templates::add(&snapshot, &canvases, t, options, &values)?;
        if self.exec(command) {
            self.toast(
                format!(
                    "Added {}'s scenes. Switch between them to see items glide; Ctrl+Z to undo",
                    t.name
                ),
                false,
            );
        }
        Ok(())
    }

    /// Cancels "New setup": back to the setup that was open.
    pub fn wizard_cancel(&mut self) {
        let Some(previous) = self.previous_setup.take() else {
            return;
        };
        self.collection = previous;
        if let Some(w) = self.window() {
            w.set_wizard_setup_name("".into());
            w.set_collection_name(self.collection_name().into());
            w.set_startup("ready".into());
        }
        self.refresh_setups();
    }

    pub fn recovery(&mut self, restore: bool) {
        let loaded = if restore {
            persist::load(&persist::recovery_path(&self.collection)).and_then(|l| {
                persist::save(&self.collection, &l.project)?;
                Ok(l)
            })
        } else {
            persist::load(&self.collection)
        };
        let _ = persist::discard_recovery(&self.collection);
        match loaded {
            Ok(l) => {
                self.start(l.project);
                if restore {
                    self.toast("Restored your unsaved changes".into(), false);
                }
            }
            Err(e) => {
                self.toast(format!("Recovery failed: {e}"), true);
                if let Ok(l) = persist::load(&self.collection) {
                    self.start(l.project);
                }
            }
        }
    }

    /// Lets hardware encoders take frames straight from the GPU (Windows; on unless the
    /// hidden `gpu_encode` setting turns it off).
    fn gpu_export(&self) -> Option<Arc<dyn estream_engine::GpuExport>> {
        if !self.settings.gpu_encode {
            tracing::info!("GPU frames for encoders turned off in settings");
            return None;
        }
        #[cfg(windows)]
        {
            // The planes are rendered by the engine, so they live on its device.
            estream_media::gpu_frames::export(&self.engine_gpu)
                .map(|e| e as Arc<dyn estream_engine::GpuExport>)
        }
        #[cfg(not(windows))]
        None
    }

    fn start(&mut self, mut project: Project) {
        drop_leftover_pages(&mut project);
        let project = self.with_shared_reactions(project);
        let project = self.with_shared_macros(project);
        let project = self.with_shared_variables(project);
        let mut registry = estream_engine::SourceRegistry::with_builtins();
        estream_capture::register_all(&mut registry);
        estream_media::media_source::register(&mut registry);
        // Music needs the Jamendo client ID (public, like the Twitch one); builds without it
        // show the source as unavailable.
        estream_media::music_source::configure(
            option_env!("CLUTCH_JAMENDO_CLIENT_ID"),
            self.paths.now_playing(),
        );
        estream_media::music_source::register(&mut registry);
        // Overlay pages need the server's address before their sources are created.
        self.start_overlay_server();
        estream_capture::media::browser::set_server(crate::overlay::serve_page);
        registry.register(crate::overlay::alerts::source_type());
        registry.register(crate::overlay::chat::source_type());
        registry.register(crate::overlay::soundboard::source_type());
        registry.register(estream_media::soundboard::source_type());
        if let Some(w) = self.window() {
            w.set_source_types(ModelRc::new(VecModel::from(source_types(&registry))));
        }
        let config = EngineConfig {
            registry,
            gpu: Some(self.engine_gpu.clone()),
            collection_path: Some(self.collection.clone()),
            gpu_export: self.gpu_export(),
            ..Default::default()
        };
        // The camera follows the collection (it reads from the engine being replaced).
        let had_vcam = self.vcam.take().map(|cam| cam.stop()).is_some();
        if let Some(old) = &self.engine {
            self.clipper.studio_engine_closing(old);
        }
        match Engine::start(project, config) {
            Ok(engine) => {
                self.subscription = Some(engine.subscribe());
                if let Some(api) = &mut self.api {
                    api.collection_changed();
                }
                self.engine = Some(engine);
                self.settings.last_collection = Some(self.collection.clone());
                if let Some(w) = self.window() {
                    w.set_startup("ready".into());
                    w.set_collection_name(self.collection_name().into());
                    w.set_window_title(format!("Clutch — {}", self.collection_name()).into());
                    w.invoke_zoom_fit();
                }
                self.refresh();
                if had_vcam {
                    self.start_vcam();
                }
            }
            Err(e) => self.toast(format!("Engine failed to start: {e}"), true),
        }
    }

    /// Saves settings and stops the engine (which saves the collection).
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.save_clip_title();
        // Remote clients hear about it first (ExitStarted), then their sessions close.
        if let Some(api) = self.api.take() {
            api.shutdown();
        }
        if let Some(cam) = self.vcam.take() {
            cam.stop();
        }
        // Finish files cleanly before the engine goes away.
        self.clipper.shutdown(self.engine.as_ref());
        if let Some(engine) = &self.engine {
            if let Some(rec) = self.recording.take() {
                let _ = rec.stop(engine);
            }
            if let Some(replay) = self.replay.take() {
                let _ = replay.stop(engine);
            }
            if let Some(stream) = self.stream.take() {
                let _ = stream.stop(engine);
            }
        }
        self.shutdown_source_recs();
        if let Some(w) = self.window() {
            // Closed while a clip is in fullscreen: keep the size from before it.
            self.settings.window = Some(match self.clip_fullscreen {
                Some((before, _)) => before,
                None => window_state(w.window()),
            });
            self.settings.layout = PanelLayout {
                scenes_width: w.get_scenes_width(),
                inspector_width: w.get_inspector_width(),
                bottom_height: w.get_bottom_height(),
                sources_width: w.get_sources_width(),
            };
            self.settings.inspector = InspectorState {
                tab: w.get_inspector_tab().into(),
                folded: folded_panels(&w.get_inspector_folds()),
            };
        }
        self.settings.save(&self.paths.settings());
        self.subscription = None;
        if let Some(engine) = self.engine.take() {
            engine.shutdown();
        }
        // A downloaded update installs once Clutch has closed, never while it runs.
        if !self.update_installing
            && let Some(file) = self.update_ready_file()
        {
            self.update_installing = true;
            if let Err(e) = crate::update::install_after_exit(&file, false) {
                tracing::warn!(error = %e, "couldn't start installing the update");
            }
        }
    }

    // ------------------------------------------------------------ periodic

    /// Called from a fast UI timer: preview frames, engine events, stats, toasts.
    pub fn tick(&mut self) {
        let Some(w) = self.window() else { return };
        self.sync_zoom(false);
        if self.tour.is_some() && Self::tour_blocked(&w) {
            self.tour_close(false);
        }
        self.screen_pick_tick();
        let mut changed = false;
        // Chat runs only while streaming: off air Clutch keeps no chat connections or chat
        // pages open.
        if w.get_stream_state() == 0 {
            self.stop_chat();
        } else if w.get_chat_visible() {
            self.tick_chat();
        } else {
            // The deck is being edited: overlays, channel variables and Stream event macros
            // still need the chat (events, lines).
            self.refresh_chat_tabs();
            self.tick_live_chat(&w);
        }
        self.tick_twitch();
        self.tick_youtube();
        self.tick_kick();
        self.tick_rumble();
        self.tick_chat_send();
        self.tick_stream_fill();
        self.tick_youtube_start();
        self.tick_details();
        self.poll_share();
        self.tick_upload_test();
        self.tick_speed_test();
        if self.visibility_at.elapsed() >= Duration::from_millis(250) {
            self.visibility_at = Instant::now();
            let now = window_visibility(w.window());
            if now != self.visibility {
                tracing::debug!(from = ?self.visibility, to = ?now, "window visibility");
                self.visibility = now;
            }
            if let Some(engine) = &self.engine {
                engine.set_preview_wanted(now != Visibility::Hidden);
            }
        }
        // Hidden: nothing to update on screen. In the background (e.g. a second monitor
        // while playing) pictures and meters update less often, halving the redraws.
        let hidden = self.visibility == Visibility::Hidden;
        let (picture_every, meters_every) = match self.visibility {
            Visibility::Focused => (Duration::ZERO, Duration::from_millis(33)),
            _ => (Duration::from_millis(33), Duration::from_millis(66)),
        };
        // A lighter preview while live or recording (the Basic profile); outputs keep
        // the canvas rate.
        let cap = self.settings.preview_live_fps;
        let picture_every = if cap > 0 && (self.stream.is_some() || self.recording_any()) {
            picture_every.max(Duration::from_secs(1) / cap)
        } else {
            picture_every
        };
        let picture_due = self.picture_at.elapsed() >= picture_every;
        if self.pictures_studio != self.studio {
            // The views swap images when studio mode toggles: hand them over afresh.
            self.pictures_studio = self.studio;
            self.main_picture = None;
            self.program_picture = None;
        }
        if let Some(engine) = &self.engine
            && !hidden
        {
            let snapshot = engine.snapshot();
            if let Some((canvas, on_air)) =
                self.canvas_of(&snapshot).map(|c| (c.id, c.active_scene))
            {
                // Scene cards show the last picture seen of each scene, refreshed twice a second.
                let snap = self.thumb_at.elapsed() >= Duration::from_millis(500);
                if snap {
                    self.thumb_at = Instant::now();
                }
                // Program: the main view normally, the Program view in studio mode.
                if picture_due
                    && let Some(output) = engine.canvas_output(canvas)
                    && let Some(frame) = output.latest()
                    && frame.sequence != self.last_sequence
                {
                    self.last_sequence = frame.sequence;
                    self.picture_at = Instant::now();
                    // The live scene card refreshes 4 times a second with its own image.
                    if !self.studio
                        && self.card_at.elapsed() >= Duration::from_millis(250)
                        && let Some(card) = self.card_picture.show(&self.gpu, &output, &frame)
                    {
                        self.card_at = Instant::now();
                        if let Ok(img) = slint::Image::try_from(card) {
                            w.set_card_frame(img);
                        }
                    }
                    let shown = if self.studio {
                        &mut self.program_picture
                    } else {
                        &mut self.main_picture
                    };
                    let result = show_picture(&self.gpu, shown, &output, &frame);
                    if snap
                        && result != Shown::Kept
                        && let Some(scene) = on_air
                        && let Some(picture) = shown.as_ref()
                    {
                        changed |=
                            snap_thumb(&self.gpu, &mut self.scene_thumbs, scene, picture.texture());
                    }
                    match result {
                        Shown::New(img) if self.studio => w.set_program_frame(img),
                        Shown::New(img) => w.set_preview_frame(img),
                        Shown::Kept => {}
                    }
                }
                // Studio Preview: the editable main view.
                if self.studio
                    && picture_due
                    && let Some(output) = engine.preview_output(canvas)
                    && let Some(frame) = output.latest()
                    && frame.sequence != self.last_preview_sequence
                {
                    self.last_preview_sequence = frame.sequence;
                    if self.card_at.elapsed() >= Duration::from_millis(250)
                        && let Some(card) = self.card_picture.show(&self.gpu, &output, &frame)
                    {
                        self.card_at = Instant::now();
                        if let Ok(img) = slint::Image::try_from(card) {
                            w.set_card_frame(img);
                        }
                    }
                    let result = show_picture(&self.gpu, &mut self.main_picture, &output, &frame);
                    if snap
                        && result != Shown::Kept
                        && let Some(scene) = self.preview_scene
                        && let Some(picture) = &self.main_picture
                    {
                        changed |=
                            snap_thumb(&self.gpu, &mut self.scene_thumbs, scene, picture.texture());
                    }
                    if let Shown::New(img) = result {
                        w.set_preview_frame(img);
                    }
                }
                w.set_transition_busy(engine.is_transitioning(canvas));
            }
            w.set_media_inspect(self.media_inspect());
            let (browser, status) = self.browser_inspect();
            w.set_browser_selected(browser);
            w.set_browser_status(status.into());
            let infos = engine.source_infos();
            if self
                .last_infos
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &infos))
            {
                self.last_infos = Some(infos);
                changed = true;
            }
        }
        let mut events = Vec::new();
        if let Some(sub) = &self.subscription {
            if sub.take_lagged() {
                changed = true;
            }
            while let Some(event) = sub.try_recv() {
                events.push(event);
            }
        }
        {
            for event in events {
                match event {
                    Event::Changed { changes, .. } => {
                        self.dirty = true;
                        changed = true;
                        self.tell_pages(&changes);
                    }
                    Event::Saved { .. } => {
                        self.dirty = false;
                        changed = true;
                    }
                    Event::CommandFailed { error } => self.toast(error, true),
                    Event::RecoverySaved { .. } => {
                        w.set_status_message("Autosaved".into());
                    }
                }
            }
        }
        if changed {
            self.refresh();
        }
        if !changed && !hidden && self.mixer_at.elapsed() >= meters_every {
            self.mixer_at = Instant::now();
            self.update_mixer();
        }
        if self.stats_at.elapsed() >= Duration::from_millis(500) {
            self.update_stats();
            w.set_remote_status(self.remote_status().into());
            w.set_mcp_status(self.mcp_status().into());
            w.set_mcp_clients(
                self.mcp
                    .as_ref()
                    .map(|m| m.clients().join(", "))
                    .unwrap_or_default()
                    .into(),
            );
            self.update_vcam();
            self.update_outputs();
            if w.get_automation_open() {
                self.refresh_automation(); // running state, last errors
            }
        }
        if self.toast_until.is_some_and(|t| Instant::now() >= t) {
            self.toast_until = None;
            w.set_toast_text("".into());
        }
        if self.settings.theme == ThemeMode::System
            && self.theme_checked_at.elapsed() >= Duration::from_secs(3)
        {
            self.theme_checked_at = Instant::now();
            self.apply_theme();
        }
        self.tick_api();
        self.tick_clips();
        self.tick_clips_view();
        self.tick_overlays();
        self.tick_characters();
        crate::export_pace::set_live(self.stream.is_some() || self.recording_any());
        self.tick_montages();
        self.tick_shorts();
        self.tick_soundboard();
        self.tick_automation();
        self.tick_shared_macros();
        self.tick_shared_variables();
        if self.health_at.elapsed() >= Duration::from_secs(1) {
            self.health_at = Instant::now();
            self.sample_health();
        }
    }

    fn update_stats(&mut self) {
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(canvas) = self.canvas_of(&snapshot) else {
            return;
        };
        let Some(output) = engine.canvas_output(canvas.id) else {
            return;
        };
        let rendered = output
            .stats
            .rendered
            .load(std::sync::atomic::Ordering::Relaxed);
        let elapsed = self.stats_at.elapsed().as_secs_f32();
        if self.stats_rendered > 0 && elapsed > 0.0 {
            w.set_fps(rendered.saturating_sub(self.stats_rendered) as f32 / elapsed);
        }
        self.stats_rendered = rendered;
        self.stats_at = Instant::now();
        w.set_target_fps(canvas.fps.as_f64() as f32);
        w.set_render_ms(render_ms(engine, &output) as f32);
        w.set_lagged(
            output
                .stats
                .lagged
                .load(std::sync::atomic::Ordering::Relaxed) as i32,
        );
    }

    fn toast(&mut self, text: String, error: bool) {
        if error {
            tracing::warn!(%text, "toast");
        }
        if let Some(w) = self.window() {
            w.set_toast_text(text.into());
            w.set_toast_error(error);
            w.set_toast_action("".into());
        }
        self.toast_action = None;
        self.toast_until =
            Some(Instant::now() + Duration::from_millis(if error { 4500 } else { 2200 }));
    }

    /// A toast with a button labelled `label` that does `action`; it stays up longer, to be
    /// clicked.
    fn toast_with_action(&mut self, text: String, error: bool, label: &str, action: ToastAction) {
        self.toast(text, error);
        if let Some(w) = self.window() {
            w.set_toast_action(label.into());
        }
        self.toast_action = Some(action);
        self.toast_until = Some(Instant::now() + Duration::from_secs(10));
    }

    /// The toast's button was clicked.
    pub fn toast_act(&mut self) {
        match self.toast_action.take() {
            // The lighter profile is confirmed on the Performance page, with what it changes.
            Some(ToastAction::Profile(p)) => {
                self.perf_pending = Some(p);
                self.perf_ticked.clear();
                self.refresh_settings_form();
                if let Some(w) = self.window() {
                    w.set_settings_page(0);
                    w.set_settings_open(true);
                }
            }
            Some(ToastAction::SetBitrate(i, kbps)) => {
                if let Some(d) = self.settings.destinations.get_mut(i) {
                    d.stream.bitrate_kbps = kbps;
                    let name = d.name.clone();
                    self.settings.save(&self.paths.settings());
                    self.toast(
                        format!("{name} bitrate set to {kbps} kbps for the next time you go live"),
                        false,
                    );
                }
            }
            Some(ToastAction::InstallUpdate) => self.update_download(),
            Some(ToastAction::StartYouTube(broadcast)) => self.start_youtube_broadcast(broadcast),
            Some(ToastAction::UseYouTubeKey(config, setup)) => self.use_youtube_key(config, setup),
            Some(ToastAction::OpenUrl(url)) => {
                if let Err(e) = crate::shell::open_url(&url) {
                    tracing::warn!(error = %e, %url, "couldn't open the page");
                }
            }
            Some(ToastAction::NewKey(config)) => {
                if self.details.is_some() {
                    self.show_details();
                } else {
                    self.live_start(vec![config], true);
                }
            }
            None => return,
        }
        if let Some(w) = self.window() {
            w.set_toast_text("".into());
            if w.get_settings_open() {
                self.refresh_settings_form();
            }
        }
    }

    // ------------------------------------------------------------ updates

    /// Checks for an update now (`manual`: the user clicked Check now, so say what happened).
    fn update_check(&mut self, manual: bool) {
        let s = &mut self.settings.updates;
        s.last_check = Some(chrono::Utc::now().timestamp());
        let auto = s.mode == crate::settings::UpdateMode::Auto;
        let betas = s.include_betas();
        self.settings.save(&self.paths.settings());
        self.update_manual = manual;
        crate::update::spawn(
            &self.update_phase,
            &self.update_progress,
            self.paths.updates(),
            betas,
            auto,
            None,
        );
    }

    /// Downloads the update that was found (Install in Tell me mode).
    fn update_download(&mut self) {
        let found = match &*self.update_phase.lock().unwrap_or_else(|e| e.into_inner()) {
            crate::update::Phase::Available(r) => Some(r.clone()),
            _ => None,
        };
        if let Some(release) = found {
            crate::update::spawn(
                &self.update_phase,
                &self.update_progress,
                self.paths.updates(),
                true,
                true,
                Some(release),
            );
            self.toast(
                "Downloading the update. It installs when you close Clutch.".into(),
                false,
            );
        }
    }

    fn update_ready_file(&self) -> Option<PathBuf> {
        match &*self.update_phase.lock().unwrap_or_else(|e| e.into_inner()) {
            crate::update::Phase::Ready(_, path) => Some(path.clone()),
            _ => None,
        }
    }

    /// "Restart to update": installs now, unless something is being recorded or streamed.
    pub fn update_restart(&mut self) {
        if self.recording_any() || !self.stream_dests.is_empty() {
            self.toast(
                "Finish recording or streaming first. The update also installs when you close Clutch."
                    .into(),
                false,
            );
            return;
        }
        let Some(file) = self.update_ready_file() else {
            return;
        };
        match crate::update::install_after_exit(&file, true) {
            Ok(()) => {
                self.update_installing = true;
                self.shutdown();
                let _ = slint::quit_event_loop();
            }
            Err(e) => self.toast(format!("Couldn't install the update: {e}"), true),
        }
    }

    /// Once a second: start scheduled checks and react when the updater moves on.
    fn update_tick(&mut self) {
        use crate::settings::UpdateMode;
        crate::update::report_last_install(&self.paths.updates());
        use crate::update::Phase;
        let mode = self.settings.updates.mode;
        if mode != UpdateMode::Off && Instant::now() >= self.update_next_check {
            self.update_next_check = Instant::now() + Duration::from_secs(6 * 3600);
            self.update_check(false);
        }
        let phase = self
            .update_phase
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        if phase == self.update_seen {
            // The download's progress moves without the phase changing.
            if matches!(phase, Phase::Downloading(_))
                && self.window().is_some_and(|w| w.get_settings_open())
            {
                self.refresh_settings_form();
            }
            return;
        }
        // A manual check reports its result (not the "Checking…" step in between).
        let manual = !matches!(phase, Phase::Checking | Phase::Downloading(_))
            && std::mem::take(&mut self.update_manual);
        match &phase {
            Phase::Available(r) if mode == UpdateMode::Notify || manual => self.toast_with_action(
                format!("Clutch {} is out", r.version.label()),
                false,
                "Install",
                ToastAction::InstallUpdate,
            ),
            Phase::Ready(r, _) => self.toast(
                format!(
                    "Clutch {} is ready. It installs when you close Clutch.",
                    r.version.label()
                ),
                false,
            ),
            Phase::UpToDate if manual => self.toast("Clutch is up to date".into(), false),
            Phase::Failed(e) if manual => {
                self.toast(format!("Couldn't check for updates: {e}"), true)
            }
            _ => {}
        }
        if let Some(w) = self.window() {
            w.set_update_ready(match &phase {
                Phase::Ready(r, _) => r.version.label().into(),
                _ => "".into(),
            });
            if w.get_settings_open() {
                self.refresh_settings_form();
            }
        }
        self.update_seen = phase;
    }

    // ------------------------------------------------------------ appearance

    pub fn apply_theme(&self) {
        let Some(w) = self.window() else { return };
        let dark = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => crate::settings::system_prefers_dark(),
        };
        let platform = w.global::<Platform>();
        platform.set_trash(crate::shell::TRASH.into());
        platform.set_key_storage(crate::secret::storage_note().into());
        platform.set_key_remembered(crate::secret::persistent());
        platform.set_vcam_installable(cfg!(windows));
        let in_app = self
            .runner
            .as_ref()
            .is_some_and(|r| r.hotkey_reach() == estream_automation::hotkeys::Reach::InApp);
        platform.set_hotkeys_note(if in_app {
            "Works while Clutch is in front: this desktop has no global hotkeys".into()
        } else {
            SharedString::new()
        });
        platform.set_focus_note(match estream_automation::focus::unavailable() {
            Some(reason) => reason.into(),
            None => SharedString::new(),
        });
        let theme = w.global::<Theme>();
        theme.set_dark(dark);
        theme.set_text_scale(self.settings.text_size.scale());
        if let Some((r, g, b)) = crate::settings::parse_hex(&self.settings.accent) {
            // Light accents (like the default ice blue) fade on white: the light theme uses a
            // deeper shade of the same colour, with white text on it.
            let shade = |c: u8| {
                if dark {
                    c
                } else {
                    (c as f32 * 0.55).round() as u8
                }
            };
            theme.set_accent(slint::Color::from_rgb_u8(shade(r), shade(g), shade(b)));
        }
    }

    /// Keeps the window's scale factor at OS scale × the zoom in effect. Runs every tick: the
    /// winit backend resets the factor to the OS value when the window changes monitor or
    /// DPI, and the monitor decides which levels fit. `force` re-applies right away.
    pub fn sync_zoom(&mut self, force: bool) {
        use slint::platform::WindowEvent;
        let Some(w) = self.window() else { return };
        let window = w.window();
        publish_window_width(&w);
        let current = window.scale_factor();
        let reset = self
            .zoom
            .applied
            .is_some_and(|a| (a - current).abs() > 1e-4);
        let due = self
            .zoom
            .checked_at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(500));
        if !(force || reset || due || self.zoom.applied.is_none()) {
            return;
        }
        self.zoom.checked_at = Some(std::time::Instant::now());
        // Before the winit window exists there is no monitor; try again next tick.
        let Some(monitor) = crate::zoom::monitor_of(window) else {
            return;
        };
        let moved = self.zoom.monitor != Some(monitor);
        self.zoom.monitor = Some(monitor);
        let (area, os_scale) = monitor;
        let chosen = self.settings.ui_zoom;
        let first = self.zoom.applied.is_none();
        let before = self.zoom.effective;
        let effective = crate::zoom::effective(chosen, Some(area), os_scale);
        self.zoom.effective = effective;
        let target = os_scale * effective.factor();
        if (current - target).abs() > 1e-4 {
            // Keep the window's physical size; only the logical layout size changes.
            let physical = window.size();
            window.dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: target,
            });
            window.dispatch_event(WindowEvent::Resized {
                size: physical.to_logical(target),
            });
            tracing::info!(
                zoom = effective.percent(),
                os_scale,
                scale_factor = target,
                "interface zoom applied"
            );
        }
        self.zoom.applied = Some(target);
        publish_window_width(&w);
        // Say so when the monitor (not the user) changed the level.
        if !first && !force && effective != before {
            if effective != chosen {
                self.toast(
                    format!(
                        "Zoom lowered to {}% to fit this screen",
                        effective.percent()
                    ),
                    false,
                );
            } else {
                self.toast(format!("Zoom back to {}%", chosen.percent()), false);
            }
        }
        if moved && w.get_settings_open() {
            self.refresh_settings_form();
        }
    }

    /// Sets the chosen zoom from Settings or a shortcut. Returns false when it doesn't fit
    /// this screen (and says so).
    fn set_zoom(&mut self, zoom: crate::settings::UiZoom) -> bool {
        let area = self.zoom.area();
        if area.is_some_and(|a| !crate::zoom::fits(zoom, a, self.zoom.os_scale())) {
            self.toast(
                format!("{}% is too large for this screen", zoom.percent()),
                true,
            );
            return false;
        }
        self.settings.ui_zoom = zoom;
        self.settings.save(&self.paths.settings());
        self.sync_zoom(true);
        true
    }

    /// Ctrl+Shift+= (`Some(true)`), Ctrl+Shift+- (`Some(false)`) and Ctrl+Shift+0 (`None`).
    fn zoom_step(&mut self, step: Option<bool>) {
        use crate::settings::UiZoom;
        let from = self.zoom.effective;
        let next = match step {
            Some(up) => crate::zoom::step(from, up, self.zoom.area(), self.zoom.os_scale()),
            None => (from != UiZoom::default()).then(UiZoom::default),
        };
        match next {
            Some(z) => {
                if self.set_zoom(z) {
                    self.toast(format!("Zoom {}%", z.percent()), false);
                }
            }
            None if step == Some(true) => self.toast(
                format!("{}% is the largest zoom for this screen", from.percent()),
                false,
            ),
            None => {}
        }
        if self.window().is_some_and(|w| w.get_settings_open()) {
            self.refresh_settings_form();
        }
    }

    /// Starts the guided tour at its first step (command palette, Settings → About).
    fn tour_start(&mut self) {
        let Some(w) = self.window() else { return };
        if w.get_startup() != "ready" {
            return;
        }
        if Self::tour_blocked(&w) {
            self.toast(
                "Take the tour when you're not streaming or recording".into(),
                false,
            );
            return;
        }
        w.set_settings_open(false);
        w.set_palette_open(false);
        w.invoke_close_pages();
        self.tour = Some(crate::tour::State::Step(0));
        self.tour_show();
    }

    /// The tour stays out of the way of a stream or a recording.
    fn tour_blocked(w: &AppWindow) -> bool {
        w.get_stream_state() != 0 || w.get_recording()
    }

    fn tour_context(&self, w: &AppWindow) -> crate::tour::Context {
        let tabs = w.get_canvas_tabs();
        crate::tour::Context {
            setup: self.collection_name(),
            canvases: tabs.iter().map(|t| t.name.to_string()).collect(),
            canvas_info: tabs
                .iter()
                .find(|t| t.active)
                .map(|t| t.info.to_string())
                .unwrap_or_default(),
            sounds: w.get_mixer_strips().row_count(),
            sources_shown: w.get_layers_open(),
            clip_hotkey: self.settings.clips.hotkey.clone(),
        }
    }

    /// Shows the tour's current state (texts are rebuilt, so they use the current names).
    fn tour_show(&mut self) {
        let Some(w) = self.window() else { return };
        let step = match self.tour {
            None => {
                w.set_tour_open(false);
                return;
            }
            Some(crate::tour::State::Offer) => crate::ui::TourStep {
                target: "offer".into(),
                title: "Want a quick tour?".into(),
                text: "A minute or two on how Clutch fits together, top level first: setups, \
                       canvases, scenes and sources. You can take it later from Ctrl+K."
                    .into(),
                index: 0,
                count: 0,
            },
            Some(crate::tour::State::Step(i)) => {
                let steps = crate::tour::steps(&self.tour_context(&w));
                let i = i.min(steps.len().saturating_sub(1));
                let Some(s) = steps.get(i) else {
                    self.tour_close(true);
                    return;
                };
                crate::ui::TourStep {
                    target: s.target.into(),
                    title: s.title.clone().into(),
                    text: s.text.clone().into(),
                    index: i as i32 + 1,
                    count: steps.len() as i32,
                }
            }
        };
        w.set_tour_step(step);
        w.set_tour_open(true);
    }

    /// The tour card's buttons and keys.
    fn tour_nav(&mut self, action: &str) {
        let Some(state) = self.tour else { return };
        let count = self
            .window()
            .map_or(0, |w| crate::tour::steps(&self.tour_context(&w)).len());
        match crate::tour::nav(state, action, count) {
            crate::tour::Outcome::Show(s) => {
                self.tour = Some(s);
                self.tour_show();
            }
            crate::tour::Outcome::Close { done } => self.tour_close(done),
        }
    }

    /// Closes the tour; `done` (finished or skipped) is remembered so it isn't offered again.
    fn tour_close(&mut self, done: bool) {
        self.tour = None;
        if let Some(w) = self.window() {
            w.set_tour_open(false);
        }
        if done && !self.settings.tour_done {
            self.settings.tour_done = true;
            self.settings.save(&self.paths.settings());
        }
    }

    fn set_theme(&mut self, mode: ThemeMode) {
        self.settings.theme = mode;
        self.apply_theme();
        self.settings.save(&self.paths.settings());
    }

    pub fn toggle_theme(&mut self) {
        let dark = self
            .window()
            .is_some_and(|w| w.global::<Theme>().get_dark());
        self.set_theme(if dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        });
    }

    fn apply_layout(&self, layout: PanelLayout) {
        let Some(w) = self.window() else { return };
        w.set_scenes_width(layout.scenes_width);
        w.set_inspector_width(layout.inspector_width);
        w.set_bottom_height(layout.bottom_height);
        w.set_sources_width(layout.sources_width);
    }

    // ------------------------------------------------------------ model → UI

    /// The canvas being edited: the selected one, or the first if it no longer exists.
    fn canvas_of<'a>(&self, snapshot: &'a Project) -> Option<&'a estream_project::Canvas> {
        self.current_canvas
            .and_then(|id| snapshot.canvas(id))
            .or_else(|| snapshot.canvases.first())
    }

    /// The scene being edited: the Preview scene in studio mode, else the program scene.
    fn edit_scene(&self, canvas: &estream_project::Canvas, snapshot: &Project) -> Option<SceneId> {
        match self.preview_scene {
            Some(id) if self.studio && snapshot.scene(id).is_some() => Some(id),
            _ => canvas.active_scene,
        }
    }

    fn canvas_and_scene(&self) -> Option<(Arc<Project>, CanvasId, Option<SceneId>)> {
        let snapshot = self.engine.as_ref()?.snapshot();
        let canvas = self.canvas_of(&snapshot)?;
        let (id, edit) = (canvas.id, self.edit_scene(canvas, &snapshot));
        Some((snapshot, id, edit))
    }

    /// Rebuilds every UI model from the latest engine snapshot.
    pub fn refresh(&mut self) {
        let Some(w) = self.window() else { return };
        w.set_scroll_pan(self.settings.scroll_pan);
        w.set_clip_hotkey(self.settings.clips.hotkey.clone().into());
        if w.get_automation_open() {
            self.refresh_automation(); // edits, undo and redo
        }
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        self.check_bare_twins(&snapshot);
        let Some(engine) = &self.engine else { return };
        let Some(canvas) = self.canvas_of(&snapshot) else {
            return;
        };
        let editing = self.edit_scene(canvas, &snapshot);
        let scene = editing.and_then(|id| snapshot.scene(id));
        let infos = engine.source_infos();
        self.refresh_transition(&w, &snapshot);
        self.refresh_canvases(&w, &snapshot);

        if let Some(sel) = self.selection
            && scene.is_none_or(|s| s.find_item(sel).is_none())
        {
            self.selection = None;
            self.drag = None;
        }
        let size_of = |id: SourceId| infos.get(&id).and_then(|i| i.size);
        self.geoms = scene
            .map(|s| interact::scene_geometry(s, &size_of))
            .unwrap_or_default();

        // Thumbnails of deleted scenes.
        self.scene_thumbs
            .retain(|id, _| snapshot.scene(*id).is_some());
        let hotkeys = scene_hotkeys(&snapshot.automation);
        sync_model(
            &self.scenes_model,
            snapshot
                .scenes_of(canvas.id)
                .map(|s| {
                    let mut items = 0;
                    s.walk(&mut |_| items += 1);
                    SceneRow {
                        id: id_str(s.id),
                        name: s.name.clone().into(),
                        thumb: self
                            .scene_thumbs
                            .get(&s.id)
                            .map(|(_, image)| image.clone())
                            .unwrap_or_default(),
                        active: Some(s.id) == editing,
                        live: Some(s.id) == canvas.active_scene,
                        items,
                        hotkey: hotkeys.get(&s.id).cloned().unwrap_or_default().into(),
                    }
                })
                .collect(),
        );

        let mut layers = Vec::new();
        if let Some(scene) = scene {
            push_layers(
                &mut layers,
                &scene.items,
                0,
                &snapshot,
                &infos,
                self.selection,
                &|s| self.source_marks(s),
            );
        }
        sync_model(&self.layers_model, layers);

        w.set_canvas_w(canvas.width as f32);
        w.set_canvas_h(canvas.height as f32);
        let fps = canvas.fps.as_f64();
        let fps = if fps.fract() == 0.0 {
            format!("{fps}")
        } else {
            format!("{fps:.2}")
        };
        w.set_canvas_info(format!("{} × {} · {fps} fps", canvas.width, canvas.height).into());
        w.set_canvas_tag(canvas_tag(canvas.width, canvas.height, &fps).into());
        w.set_can_undo(engine.can_undo());
        w.set_can_redo(engine.can_redo());
        w.set_dirty(self.dirty);

        if self
            .selected_source
            .is_some_and(|id| snapshot.source(id).is_none())
        {
            self.selected_source = None;
        }
        let (selection_box, mut inspect) = match (self.selection, scene) {
            (Some(sel), Some(scene)) => self.describe_selection(sel, scene, &snapshot, &infos),
            _ => match self.selected_source.and_then(|id| snapshot.source(id)) {
                // A global audio source picked in the mixer (not placed in this scene).
                Some(source) => (
                    CanvasBox::default(),
                    Inspect {
                        has: true,
                        id: id_str(source.id),
                        name: source.name.clone().into(),
                        kind: source.kind.clone().into(),
                        kind_label: engine
                            .registry()
                            .get(&source.kind)
                            .map_or(source.kind.clone(), |t| t.name.clone())
                            .into(),
                        problem: status_problem(infos.get(&source.id)).into(),
                        ..Default::default()
                    },
                ),
                None => (CanvasBox::default(), Inspect::default()),
            },
        };
        if inspect.has {
            inspect.no_video = !engine
                .registry()
                .get(inspect.kind.as_str())
                .is_some_and(|t| t.has_video())
                && inspect.kind != "group";
        }
        let mask_inspect = self
            .selected()
            .map(|(_, item)| self.mask_inspect(&item))
            .unwrap_or_default();
        let mask_view = self.mask_view();
        let mut selection_box = selection_box;
        if mask_view.visible {
            // The mask editor has its own handles.
            selection_box.handles = false;
        }
        w.set_selection_box(selection_box);
        w.set_mask_edit(mask_view);
        w.set_mask_inspect(mask_inspect);
        w.set_inspect(inspect);
        w.set_audio_inspect(self.audio_inspect(&snapshot));
        self.refresh_props(&snapshot);
        self.refresh_video_filters(&w, &snapshot);
        self.update_mixer();
        w.set_hover_box(self.hover_box());
    }

    fn hover_box(&self) -> CanvasBox {
        self.hover
            .and_then(|id| self.geoms.iter().find(|g| g.id == id))
            .map(|g| {
                let (c, s, r) = g.display_box();
                CanvasBox {
                    visible: true,
                    cx: c.x,
                    cy: c.y,
                    w: s.x,
                    h: s.y,
                    rotation: r,
                    handles: false,
                    locked: g.locked,
                }
            })
            .unwrap_or_default()
    }

    fn describe_selection(
        &self,
        sel: ItemId,
        scene: &Scene,
        snapshot: &Project,
        infos: &HashMap<SourceId, SourceInfo>,
    ) -> (CanvasBox, Inspect) {
        let (Some(item), Some(geom)) = (
            scene.find_item(sel),
            self.geoms.iter().find(|g| g.id == sel),
        ) else {
            return Default::default();
        };
        let (center, size, rotation) = geom.display_box();
        let selection_box = CanvasBox {
            visible: true,
            cx: center.x,
            cy: center.y,
            w: size.x,
            h: size.y,
            rotation,
            handles: geom.editable_box(),
            locked: item.locked,
        };
        let source = item.source_id().and_then(|id| snapshot.source(id));
        let kind = source.map_or("group", |s| s.kind.as_str());
        let name = item
            .name
            .clone()
            .or_else(|| source.map(|s| s.name.clone()))
            .unwrap_or_else(|| "Group".into());
        let kind_label = self
            .engine
            .as_ref()
            .and_then(|e| e.registry().get(kind).map(|t| t.name.clone()))
            .unwrap_or_else(|| kind_label(kind).to_owned());
        let t = &item.transform;
        let mark = source.map(|s| self.source_marks(s)).unwrap_or_default();
        let mut inspect = Inspect {
            has: true,
            recordable: mark.recordable,
            recording: mark.recording,
            stop_armed: mark.armed,
            record_always: source.is_some_and(|s| s.record),
            id: id_str(item.id),
            name: name.into(),
            kind: kind.into(),
            kind_label: kind_label.into(),
            group: item.is_group(),
            problem: status_problem(item.source_id().and_then(|id| infos.get(&id))).into(),
            x: t.position.x,
            y: t.position.y,
            w: geom.box_size.x,
            h: geom.box_size.y,
            rotation: t.rotation,
            size_mode: SIZE_MODES
                .iter()
                .position(|m| *m == t.bounds_mode)
                .unwrap_or(0) as i32,
            crop_l: item.crop.left as f32,
            crop_t: item.crop.top as f32,
            crop_r: item.crop.right as f32,
            crop_b: item.crop.bottom as f32,
            opacity: item.opacity,
            blend: BLEND_MODES
                .iter()
                .position(|m| *m == item.blend)
                .unwrap_or(0) as i32,
            visible: item.visible,
            locked: item.locked,
            no_video: false,
            ..Default::default()
        };
        fill_fields(&mut inspect, &item.fill, self.fill_stop);
        motion_ui::animation_fields(&mut inspect, &item.animations);
        (selection_box, inspect)
    }

    // ------------------------------------------------------------ variables

    /// The Variables panel's rows: the setup's variables (edits waiting for Apply shown), then
    /// the built-in ones. `reset` rebuilds every row, so fields drop text typed into them.
    fn sync_variables(&mut self, reset: bool) {
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else {
            self.var_model.set_vec(Vec::new());
            return;
        };
        use estream_project::VarValue;
        let snapshot = engine.snapshot();
        let now = crate::variables_ui::now_ms();
        self.var_pending
            .retain(|id, _| snapshot.variables.iter().any(|v| v.id == *id));
        let mut rows: Vec<VarRow> = snapshot
            .variables
            .iter()
            .map(|v| {
                let pending = self.var_pending.get(&v.id);
                // What the editor shows: the edit waiting for Apply, else the value.
                let shown = pending
                    .and_then(|p| VarValue::from_json(v.kind(), p))
                    .unwrap_or_else(|| v.value.clone());
                let text = match pending {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    _ => crate::variables_ui::edit_text(&shown, now),
                };
                let options: Vec<SharedString> = v
                    .options
                    .iter()
                    .map(|o| crate::variables_ui::option_label(o).into())
                    .collect();
                let current = match &shown {
                    VarValue::Choice(c) => c.clone(),
                    _ => String::new(),
                };
                VarRow {
                    id: v.id.to_string().into(),
                    name: v.name.as_str().into(),
                    kind: crate::variables_ui::kind_index(v.kind()),
                    text: text.into(),
                    on: matches!(shown, VarValue::Toggle(true)),
                    color: match &shown {
                        VarValue::Color(c) => to_color(*c),
                        _ => slint::Color::default(),
                    },
                    index: v
                        .options
                        .iter()
                        .position(|o| *o == current)
                        .map_or(-1, |i| i as i32),
                    options: ModelRc::new(VecModel::from(options)),
                    options_text: v.options.join("\n").into(),
                    running: matches!(&v.value, VarValue::Countdown(c) if c.running()),
                    pending: pending.is_some(),
                    shared: v.shared,
                    uses: crate::variables_ui::uses(&snapshot, v.id) as i32,
                    builtin: false,
                    note: SharedString::new(),
                }
            })
            .collect();
        let (title, category) = self.setup_title_category();
        let uptime = self
            .stream
            .as_ref()
            .map(|s| estream_project::variables::clock(s.elapsed().as_millis() as i64))
            .unwrap_or_default();
        let time = chrono::Local::now().format("%-I:%M %p").to_string();
        for (name, value) in [
            ("title", title),
            ("category", category),
            ("uptime", uptime),
            ("time", time),
        ] {
            rows.push(VarRow {
                name: name.into(),
                text: value.into(),
                builtin: true,
                ..Default::default()
            });
        }
        // The channel variables Clutch knows so far, with when each changed.
        for (name, value) in self.channel.values() {
            let at = self.channel.updated(name);
            rows.push(VarRow {
                name: name.as_str().into(),
                text: value.as_str().into(),
                builtin: true,
                note: format!("Channel · {at}").into(),
                ..Default::default()
            });
        }
        // The Studio panel lists the selected scene's variables unless asked for all; the
        // Automation page always lists all. Edits waiting for Apply stay in view.
        let scene = (!self.var_all && !w.get_automation_open())
            .then(|| self.canvas_and_scene().and_then(|(_, _, scene)| scene))
            .flatten();
        let total = rows.len();
        if let Some(scene) = scene {
            let used = crate::variables_ui::used_in_scene(&snapshot, scene);
            rows.retain(|r| {
                let name = r.name.as_str();
                r.pending || used.contains(name) || self.var_kept.contains(name)
            });
        }
        w.set_var_scene_only(scene.is_some());
        w.set_var_hidden((total - rows.len()) as i32);
        w.set_var_pending(self.var_pending.len() as i32);
        if reset {
            self.var_model.set_vec(rows);
        } else {
            sync_model(&self.var_model, rows);
        }
    }

    /// The open setup's saved stream title and game category (Kick's, else Twitch's, else
    /// YouTube's title), for the built-in variables.
    fn setup_title_category(&self) -> (String, String) {
        let setup = self.collection_name();
        let set = self.settings.chosen_set(&setup);
        let own: Vec<_> = self
            .settings
            .destinations
            .iter()
            .map(|d| d.own_details(&setup, &set))
            .collect();
        let first = |values: Vec<&String>| {
            values
                .into_iter()
                .map(|s| s.trim())
                .find(|s| !s.is_empty())
                .unwrap_or_default()
                .to_owned()
        };
        let kick = own.iter().filter_map(|d| d.kick.as_ref());
        let twitch = own.iter().filter_map(|d| d.twitch.as_ref());
        let youtube = own.iter().filter_map(|d| d.youtube.as_ref());
        let title = first(
            kick.clone()
                .map(|k| &k.title)
                .chain(twitch.clone().map(|t| &t.title))
                .chain(youtube.map(|y| &y.title))
                .collect(),
        );
        let category = first(
            kick.map(|k| &k.category)
                .chain(twitch.map(|t| &t.category))
                .collect(),
        );
        (title, category)
    }

    /// A Variables panel action: `edit`, `choose`, `browse`, `apply`, `revert`, `start`,
    /// `stop`, `add`, `rename`, `retype`, `options`, `share`, `move` or `remove`.
    pub fn var_act(&mut self, kind: &str, id: &str, value: &str) {
        use estream_project::{VarKind, VarValue, Variable};
        use serde_json::Value;
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let var = uuid::Uuid::parse_str(id)
            .ok()
            .map(estream_core::VariableId)
            .and_then(|id| snapshot.variables.iter().find(|v| v.id == id))
            .cloned();
        let index = || {
            var.as_ref()
                .and_then(|v| snapshot.variables.iter().position(|x| x.id == v.id))
        };
        // A variable with changes made by `change`, as one command.
        let update = |change: &dyn Fn(&mut Variable)| {
            var.clone().map(|mut v| {
                change(&mut v);
                Command::UpdateVariable { variable: v }
            })
        };
        let mut reset = false;
        let command = match kind {
            "edit" | "choose" | "browse" => {
                let Some(v) = &var else { return };
                let typed = match kind {
                    "choose" => value
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| v.options.get(i))
                        .map(|o| Value::String(o.clone())),
                    "browse" => {
                        let mut dialog = crate::file_dialog::new().set_title("Choose a file");
                        let ext = v.filter.extensions();
                        if !ext.is_empty() {
                            dialog = dialog.add_filter("Supported files", ext);
                        }
                        reset = true;
                        dialog
                            .pick_file()
                            .map(|p| Value::String(p.to_string_lossy().into_owned()))
                    }
                    _ if v.kind() == VarKind::Toggle => Some(Value::Bool(value == "true")),
                    _ => Some(Value::String(value.to_owned())),
                };
                let Some(typed) = typed else { return };
                // Back to the applied value: nothing waits.
                if VarValue::from_json(v.kind(), &typed).as_ref() == Some(&v.value) {
                    self.var_pending.remove(&v.id);
                } else {
                    self.var_pending.insert(v.id, typed);
                }
                self.sync_variables(reset);
                return;
            }
            "apply" => {
                let mut set = Vec::new();
                for (id, typed) in &self.var_pending {
                    let Some(v) = snapshot.variables.iter().find(|v| v.id == *id) else {
                        continue;
                    };
                    match VarValue::from_json(v.kind(), typed).filter(|x| v.accepts(x)) {
                        Some(x) => set.push((*id, x)),
                        None => {
                            self.toast(
                                format!(
                                    "“{}” takes {}: nothing was applied",
                                    v.name,
                                    v.kind().label().to_lowercase()
                                ),
                                true,
                            );
                            return;
                        }
                    }
                }
                self.var_pending.clear();
                if set.is_empty() {
                    self.sync_variables(true);
                    return;
                }
                reset = true;
                Some(Command::SetVariables { set })
            }
            "revert" => {
                self.var_pending.clear();
                self.sync_variables(true);
                return;
            }
            "start" => {
                let Some(v) = &var else { return };
                if let Err(e) = self.start_countdown_now(&v.name, value) {
                    self.toast(e, true);
                }
                self.sync_variables(true);
                return;
            }
            "stop" => var.as_ref().map(|v| Command::SetVariables {
                set: vec![(v.id, VarValue::Countdown(Default::default()))],
            }),
            // The Studio panel: this scene's variables ("scene") or all of them ("all").
            "scope" => {
                self.var_all = value == "all";
                self.var_kept.clear();
                self.sync_variables(true);
                return;
            }
            "add" => {
                let name = id.trim();
                if let Err(e) = crate::variables_ui::check_new_name(&snapshot, name, None) {
                    self.toast(e, true);
                    return;
                }
                let kind = value
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| VarKind::ALL.get(i).copied())
                    .unwrap_or(VarKind::Text);
                reset = true;
                self.var_kept.insert(name.to_owned());
                Some(Command::AddVariable {
                    variable: Variable::new(name, VarValue::empty(kind)),
                    index: usize::MAX,
                })
            }
            "rename" => {
                let Some(v) = &var else { return };
                let name = value.trim();
                if name == v.name {
                    return;
                }
                if let Err(e) = crate::variables_ui::check_new_name(&snapshot, name, Some(v.id)) {
                    self.toast(e, true);
                    self.sync_variables(true); // back to the old name in the field
                    return;
                }
                // `{placeholders}` still use the old name: keep it in a one-scene list.
                self.var_kept.insert(name.to_owned());
                update(&|v| v.name = name.to_owned())
            }
            "retype" => {
                let Some(kind) = value
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| VarKind::ALL.get(i).copied())
                else {
                    return;
                };
                if let Some(v) = &var {
                    self.var_pending.remove(&v.id);
                }
                reset = true;
                update(&|v| {
                    if v.kind() == kind {
                        return;
                    }
                    // Keep what converts (a number typed as text, a choice as text…).
                    let old = match &v.value {
                        VarValue::Countdown(_) => Value::Null,
                        x => x.to_page(),
                    };
                    v.value =
                        VarValue::from_json(kind, &old).unwrap_or_else(|| VarValue::empty(kind));
                    if kind == VarKind::Choice {
                        if let VarValue::Choice(c) = &v.value
                            && !c.is_empty()
                            && !v.options.contains(c)
                        {
                            v.options.push(c.clone());
                        }
                    } else {
                        v.options.clear();
                    }
                })
            }
            "options" => {
                reset = true;
                update(&|v| {
                    v.options = value
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect();
                    v.options.dedup();
                    if let VarValue::Choice(c) = &v.value
                        && !v.options.is_empty()
                        && !v.options.contains(c)
                    {
                        v.value = VarValue::Choice(v.options[0].clone());
                    }
                })
            }
            "share" => update(&|v| v.shared = value == "true"),
            "move" => {
                let (Some(v), Some(i)) = (&var, index()) else {
                    return;
                };
                let to = if value.starts_with('-') {
                    i.saturating_sub(1)
                } else {
                    i + 1
                };
                reset = true;
                Some(Command::MoveVariable {
                    variable: v.id,
                    index: to,
                })
            }
            "remove" => {
                reset = true;
                var.as_ref()
                    .map(|v| Command::RemoveVariable { variable: v.id })
            }
            _ => None,
        };
        if let Some(command) = command {
            self.exec(command);
        }
        self.sync_variables(reset);
    }

    /// The Variables panel's color picker changed the color of variable `id`.
    fn var_color(&mut self, id: estream_core::VariableId, color: slint::Color) {
        let c = from_color(color);
        self.var_pending
            .insert(id, serde_json::Value::String(hex(c)));
        self.sync_variables(false);
    }

    /// Starts countdown `name` for the minutes in `spec`, or to the clock time in it.
    fn start_countdown_now(&mut self, name: &str, spec: &str) -> Result<(), String> {
        let engine = self.engine.as_ref().ok_or("no setup is open")?;
        let snapshot = engine.snapshot();
        let var = estream_project::variables::named(&snapshot.variables, name.trim())
            .filter(|v| v.kind() == estream_project::VarKind::Countdown)
            .ok_or_else(|| format!("There's no countdown “{}”", name.trim()))?;
        let now = chrono::Local::now();
        let length = crate::variables_ui::countdown_length(spec, now.naive_local())?;
        let ends = now.timestamp_millis() + length.num_milliseconds();
        engine
            .execute(Command::SetVariables {
                set: vec![(
                    var.id,
                    estream_project::VarValue::Countdown(estream_project::Countdown::ending_at(
                        ends,
                    )),
                )],
            })
            .map_err(|e| e.to_string())?;
        self.dirty = true;
        Ok(())
    }

    /// Fires "Countdown ends" once for each countdown that has just reached zero (not for
    /// ones that ended long ago, e.g. in a setup opened later).
    fn check_countdowns(&mut self) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let now = crate::variables_ui::now_ms();
        let mut done = Vec::new();
        for v in &snapshot.variables {
            if let estream_project::VarValue::Countdown(estream_project::Countdown {
                ends_at_ms: Some(end),
                paused_left_ms: None,
            }) = &v.value
                && *end <= now
                && now - *end < 10_000
                && self.countdowns_done.insert((v.id, *end))
            {
                done.push(v.name.clone());
            }
        }
        if done.is_empty() {
            return;
        }
        if let Some(mut runner) = self.runner.take() {
            for name in &done {
                runner.countdown_finished(name, Instant::now());
            }
            self.runner = Some(runner);
        }
    }

    /// A setting's link button: bind it to the variable `choice` names, make a variable from
    /// it (`+`), unbind it (`-`), or show the bound variable (`open`).
    pub fn prop_bind(&mut self, key: &str, choice: &str) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(def) = self
            .current_source(&snapshot)
            .and_then(|id| snapshot.source(id))
            .cloned()
        else {
            return;
        };
        let bind = |variable| Command::BindSetting {
            source: def.id,
            key: key.to_owned(),
            variable,
        };
        let command = match choice {
            "open" => {
                if let Some(w) = self.window() {
                    w.set_variables_open(true);
                }
                self.sync_variables(true);
                return;
            }
            "-" => bind(None),
            "+" => {
                let Some(prop) = self.prop(key) else { return };
                let value = def
                    .settings
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| prop.default.clone());
                // A page input makes the variable it suggests; other settings one named after
                // their label.
                let input = page_input(&def, key);
                let wanted = input
                    .as_ref()
                    .and_then(|f| f.suggested().map(str::to_owned))
                    .unwrap_or_else(|| prop.label.clone());
                let name = crate::variables_ui::free_name(&snapshot, &wanted);
                let mut variable = match &input {
                    Some(f) => f.new_variable(&name),
                    None => crate::variables_ui::from_setting(&name, &prop, &value),
                };
                if let Some(v) = estream_project::VarValue::from_json(variable.kind(), &value)
                    .filter(|v| {
                        variable.accepts(v)
                            && variable.kind() != estream_project::VarKind::Countdown
                    })
                {
                    variable.value = v;
                }
                let id = variable.id;
                Command::Batch {
                    commands: vec![
                        Command::AddVariable {
                            variable,
                            index: usize::MAX,
                        },
                        bind(Some(id)),
                    ],
                }
            }
            name => match estream_project::variables::named(&snapshot.variables, name) {
                Some(v) => bind(Some(v.id)),
                None => return,
            },
        };
        self.exec(command);
        self.sync_variables(true);
    }

    /// Binds each input of the selected page to the variable it suggests, making the
    /// variables that don't exist yet, as one step ("Connect to variables").
    pub fn connect_page_inputs(&mut self) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(def) = self
            .current_source(&snapshot)
            .and_then(|id| snapshot.source(id))
            .cloned()
        else {
            return;
        };
        let file = def.settings.get("file").and_then(serde_json::Value::as_str);
        let Some(Ok(manifest)) = file.map(str::trim).filter(|f| !f.is_empty()).and_then(|f| {
            estream_capture::media::page_fields::load(
                &estream_capture::media::page_fields::resolve(f),
            )
        }) else {
            self.toast(
                "This page has no clutch.json listing its inputs".into(),
                true,
            );
            return;
        };
        let mut commands = Vec::new();
        let mut made = Vec::new();
        let mut bound = 0;
        for field in &manifest.fields {
            let Some(name) = field.suggested() else {
                continue;
            };
            let earlier = made.iter().find(|(n, _)| n == name).map(|(_, id)| *id);
            let id = match (
                estream_project::variables::named(&snapshot.variables, name),
                earlier,
            ) {
                (Some(v), _) => v.id,
                (None, Some(id)) => id,
                (None, None) if estream_project::variables::check_name(name).is_err() => continue,
                (None, None) => {
                    let variable = field.new_variable(name);
                    let id = variable.id;
                    made.push((name.to_owned(), id));
                    commands.push(Command::AddVariable {
                        variable,
                        index: usize::MAX,
                    });
                    id
                }
            };
            if def.bindings.get(&field.key()) != Some(&id) {
                bound += 1;
                commands.push(Command::BindSetting {
                    source: def.id,
                    key: field.key(),
                    variable: Some(id),
                });
            }
        }
        if commands.is_empty() {
            self.toast(
                "Every input that names a variable is connected".into(),
                false,
            );
            return;
        }
        if self.exec(Command::Batch { commands }) {
            let made = made.len();
            self.toast(
                match made {
                    0 => format!("{bound} inputs connected"),
                    1 => format!("{bound} inputs connected; 1 variable made"),
                    _ => format!("{bound} inputs connected; {made} variables made"),
                },
                false,
            );
        }
        self.sync_variables(true);
    }

    // ------------------------------------------------------------ commands

    fn exec(&mut self, mut command: Command) -> bool {
        let Some(engine) = &self.engine else {
            return false;
        };
        crate::camera::join_added(&engine.snapshot(), &mut command);
        match engine.execute(command) {
            Ok(_) => {
                self.dirty = true;
                self.refresh();
                true
            }
            Err(e) => {
                self.toast(e.to_string(), true);
                false
            }
        }
    }

    fn selected(&self) -> Option<(SceneId, SceneItem)> {
        let (snapshot, _, scene) = self.canvas_and_scene()?;
        let scene = snapshot.scene(scene?)?;
        let item = scene.find_item(self.selection?)?.clone();
        Some((scene.id, item))
    }

    fn update_selected(&mut self, patch: ItemPatch) {
        if let Some((scene, item)) = self.selected() {
            self.exec(Command::UpdateItem {
                scene,
                item: item.id,
                patch,
            });
        }
    }

    pub fn scene_activate(&mut self, id: &str) {
        let Some((_, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(uuid) = parse_id(id) else { return };
        self.selection = None;
        let scene = SceneId(uuid);
        if self.studio {
            self.show_in_preview(canvas, scene);
        } else if let Some(engine) = &self.engine
            && let Err(e) = engine.transition_to(canvas, scene, None)
        {
            self.toast(e.to_string(), true);
        }
    }

    /// Studio mode: shows `scene` in the Preview (off-air).
    fn show_in_preview(&mut self, canvas: CanvasId, scene: SceneId) {
        self.preview_scene = Some(scene);
        if let Some(engine) = &self.engine {
            engine.set_preview_scene(canvas, Some(scene));
        }
        self.refresh();
    }

    /// Adds a scene and shows it: in the Preview in studio mode, else on program.
    fn add_scene_and_show(&mut self, canvas: CanvasId, scene: Scene, index: usize) -> bool {
        let id = scene.id;
        let mut commands = vec![Command::AddScene { scene, index }];
        if !self.studio {
            commands.push(Command::SetActiveScene {
                canvas,
                scene: Some(id),
            });
        }
        if !self.exec(Command::Batch { commands }) {
            return false;
        }
        self.selection = None;
        if self.studio {
            self.show_in_preview(canvas, id);
        }
        true
    }

    pub fn scene_add(&mut self) {
        let Some((snapshot, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        let name = unique_name("Scene", snapshot.scenes.iter().map(|s| s.name.as_str()));
        let scene = Scene::new(name, canvas);
        let id = scene.id;
        if self.add_scene_and_show(canvas, scene, usize::MAX)
            && let Some(w) = self.window()
        {
            w.set_renaming_scene(id_str(id));
        }
    }

    pub fn scene_duplicate(&mut self, id: &str) {
        let Some((snapshot, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(source) = parse_id(id).and_then(|u| snapshot.scene(SceneId(u))) else {
            return;
        };
        let index = snapshot
            .scenes
            .iter()
            .position(|s| s.id == source.id)
            .map_or(usize::MAX, |i| i + 1);
        let mut copy = Scene::new(
            unique_name(
                &format!("{} copy", source.name),
                snapshot.scenes.iter().map(|s| s.name.as_str()),
            ),
            canvas,
        );
        copy.items = source.items.iter().map(fresh_ids).collect();
        self.add_scene_and_show(canvas, copy, index);
    }

    pub fn scene_remove(&mut self, id: &str) {
        let Some((snapshot, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        if snapshot.scenes_of(canvas).count() <= 1 {
            self.toast("A canvas needs at least one scene".into(), true);
            return;
        }
        if let Some(uuid) = parse_id(id) {
            let name = snapshot
                .scene(SceneId(uuid))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            if self.exec(Command::delete_scene(&snapshot, SceneId(uuid))) {
                self.toast(format!("Deleted “{name}” — Ctrl+Z to undo"), false);
            }
        }
    }

    pub fn scene_rename(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        if let Some(uuid) = parse_id(id)
            && snapshot
                .scene(SceneId(uuid))
                .is_some_and(|s| s.name != name)
        {
            self.exec(Command::RenameScene {
                scene: SceneId(uuid),
                name: name.into(),
            });
        }
    }

    pub fn layer_select(&mut self, id: &str) {
        self.selected_source = None;
        self.selection = parse_id(id).map(ItemId);
        self.refresh();
    }

    pub fn layer_toggle(&mut self, id: &str, lock: bool) {
        let Some((snapshot, _, Some(scene))) = self.canvas_and_scene() else {
            return;
        };
        let Some(item_id) = parse_id(id).map(ItemId) else {
            return;
        };
        let Some(item) = snapshot.scene(scene).and_then(|s| s.find_item(item_id)) else {
            return;
        };
        let patch = if lock {
            ItemPatch {
                locked: Some(!item.locked),
                ..Default::default()
            }
        } else {
            ItemPatch {
                visible: Some(!item.visible),
                ..Default::default()
            }
        };
        self.exec(Command::UpdateItem {
            scene,
            item: item_id,
            patch,
        });
    }

    pub fn add_source(&mut self, kind: &str) {
        self.add_source_with(kind, None);
    }

    /// The answer to "Capture the game's sound too?": adds the Game capture, and with
    /// `remember` later ones follow the answer without asking.
    pub fn game_audio_answer(&mut self, capture: bool, remember: bool) {
        if let Some(w) = self.window() {
            w.set_game_audio_open(false);
        }
        if remember {
            self.settings.game_audio = if capture {
                GameAudio::Capture
            } else {
                GameAudio::Skip
            };
            self.settings.save(&self.paths.settings());
        }
        self.add_source_with("game_capture", Some(capture));
    }

    /// `game_audio`: whether a Game capture captures the game's sound (`None` = decide, asking
    /// when Desktop or Application audio already plays it).
    fn add_source_with(&mut self, kind: &str, game_audio: Option<bool>) {
        let Some((snapshot, _, Some(scene))) = self.canvas_and_scene() else {
            self.toast("Create a scene first".into(), true);
            return;
        };
        let Some(canvas) = self.canvas_of(&snapshot) else {
            return;
        };
        let canvas_size = Vec2::new(canvas.width as f32, canvas.height as f32);
        let Some(source_type) = self
            .engine
            .as_ref()
            .and_then(|e| e.registry().get(kind).cloned())
        else {
            self.toast(format!("“{kind}” sources aren't available yet"), true);
            return;
        };
        // Start from the schema defaults (first monitor, first camera, …).
        let mut settings = source_type
            .schema(&serde_json::json!({}))
            .with_defaults(&serde_json::json!({}));
        if kind == "game_capture" {
            let heard_by = snapshot
                .sources
                .iter()
                .find(|s| matches!(s.kind.as_str(), "audio_output" | "app_audio"));
            let capture = match (game_audio, heard_by, self.settings.game_audio) {
                (Some(on), ..) => on,
                // Nothing else plays the game, so the capture brings its sound.
                (None, None, _) => true,
                (None, Some(_), GameAudio::Capture) => true,
                (None, Some(_), GameAudio::Skip) => false,
                (None, Some(heard_by), GameAudio::Ask) => {
                    if let Some(w) = self.window() {
                        w.set_game_audio_heard_by(heard_by.name.clone().into());
                        w.set_game_audio_open(true);
                    }
                    return;
                }
            };
            settings["audio"] = capture.into();
        }
        let transform = match kind {
            "color" => {
                let (w, h) = (canvas.width / 3, canvas.height / 3);
                let accent =
                    crate::settings::parse_hex(&self.settings.accent).unwrap_or((108, 140, 255));
                settings["width"] = w.into();
                settings["height"] = h.into();
                settings["color"] =
                    serde_json::to_value(Rgba8::new(accent.0, accent.1, accent.2, 255))
                        .unwrap_or_default();
                estream_core::ItemTransform {
                    position: (canvas_size - Vec2::new(w as f32, h as f32)) * 0.5,
                    ..Default::default()
                }
            }
            "test_pattern" => {
                settings["width"] = canvas.width.into();
                settings["height"] = canvas.height.into();
                interact::fit_to_canvas(canvas_size)
            }
            "display_capture" | "window_capture" | "game_capture" | "camera" => {
                interact::fit_to_canvas(canvas_size)
            }
            "text" => estream_core::ItemTransform {
                position: canvas_size * 0.08,
                ..Default::default()
            },
            _ => estream_core::ItemTransform::default(),
        };
        let name = unique_name(
            &source_type.name,
            snapshot.sources.iter().map(|s| s.name.as_str()),
        );
        let mut source = SourceDef::new(name, kind, settings);
        // Media and pages are heard by the streamer too (Desktop Audio leaves that playback out).
        if matches!(kind, "media" | "browser") {
            source.audio.monitoring = Monitoring::MonitorAndOutput;
        }
        let mut item = SceneItem::source(source.id);
        item.transform = transform;
        let item_id = item.id;
        if self.exec(Command::Batch {
            commands: vec![
                Command::AddSource {
                    source,
                    index: usize::MAX,
                },
                Command::AddItem {
                    scene,
                    parent: None,
                    index: usize::MAX,
                    item,
                },
            ],
        }) {
            self.selection = Some(item_id);
            self.refresh();
        }
    }

    // ------------------------------------------------------------ outputs

    /// Opens Settings at the stream destinations (e.g. when something is missing).
    fn open_stream_settings(&mut self) {
        if self.dest_selected.is_none() && !self.settings.destinations.is_empty() {
            self.dest_selected = Some(0);
        }
        self.refresh_settings_form();
        if let Some(w) = self.window() {
            w.set_settings_page(1);
            w.set_settings_open(true);
        }
    }

    /// Opens the quick Go Live box: pick a platform, paste the key.
    fn open_golive(&mut self) {
        let Some(w) = self.window() else { return };
        w.set_golive_platforms(ModelRc::new(VecModel::from(
            Service::PLATFORMS
                .iter()
                .map(|s| SharedString::from(s.label()))
                .collect::<Vec<_>>(),
        )));
        w.set_golive_platform(-1);
        w.set_golive_signin_label(SharedString::new());
        self.golive_signin = None;
        w.set_golive_key(SharedString::new());
        w.set_golive_server(SharedString::new());
        w.set_golive_needs_server(false);
        w.set_golive_message(SharedString::new());
        w.set_golive_message_error(false);
        w.set_golive_auto(SharedString::new());
        w.set_golive_open(true);
        // Measure the upload while the key is pasted, unless a recent test already did.
        if self
            .settings
            .upload
            .is_none_or(|t| t.age_seconds() > GOLIVE_TEST_REUSE_SECONDS)
        {
            self.start_upload_test(UploadFor::GoLive);
        }
    }

    /// The bitrate a destination added from the Go Live box gets: its share of the tested
    /// upload next to the other enabled destinations, or the platform's table value.
    fn golive_kbps(&self, service: Service, width: u32, height: u32, fps: f64) -> u32 {
        let table = service.recommended_kbps(width, height, fps);
        // While a new test runs, the saved one is too old to go by.
        let Some(test) = self.settings.upload.filter(|_| self.upload_test.is_none()) else {
            return table;
        };
        let mut needs: Vec<_> = self
            .stream_needs(None)
            .into_iter()
            .filter(|n| n.enabled && n.service != service)
            .collect();
        needs.push(crate::performance::StreamNeed {
            service,
            enabled: true,
            current_kbps: table,
            audio_kbps: estream_media::StreamSettings::default().audio_bitrate_kbps,
            width,
            height,
            fps,
        });
        crate::performance::budget(test.kbps, &needs)
            .last()
            .copied()
            .flatten()
            .map_or(table, |fit| fit.kbps)
    }

    /// The canvas of the open setup that is taller than it is wide, if it has one.
    fn portrait_canvas(&self) -> Option<CanvasId> {
        let snapshot = self.engine.as_ref()?.snapshot();
        snapshot
            .canvases
            .iter()
            .find(|c| c.height > c.width)
            .map(|c| c.id)
    }

    /// The canvas a new destination on `service` streams (`None`: the first one), and its size
    /// and frame rate.
    fn service_canvas(&self, service: Service) -> (Option<CanvasId>, u32, u32, f64) {
        let id = service
            .is_portrait()
            .then(|| self.portrait_canvas())
            .flatten();
        self.engine
            .as_ref()
            .and_then(|e| {
                let s = e.snapshot();
                let c = Self::resolve_canvas(&s, id).and_then(|c| s.canvas(c))?;
                Some((id, c.width, c.height, c.fps.as_f64()))
            })
            .unwrap_or((None, 1920, 1080, 60.0))
    }

    fn golive_service(w: &AppWindow) -> Option<Service> {
        Service::PLATFORMS
            .get(usize::try_from(w.get_golive_platform()).ok()?)
            .copied()
    }

    /// What Clutch picks for a platform, shown under the key.
    fn golive_auto_line(&self, service: Service) -> String {
        let (_, width, height, fps) = self.service_canvas(service);
        let encoder = match self.gpu.info.vendor {
            0x10de => "NVIDIA NVENC",
            0x1002 | 0x1022 => "AMD AMF",
            0x8086 => "Intel Quick Sync",
            _ => "software encoder",
        };
        let kbps = self.golive_kbps(service, width, height, fps);
        let upload = if matches!(self.upload_test, Some((_, UploadFor::GoLive))) {
            " Checking your upload speed…".to_owned()
        } else {
            self.settings.upload.map_or(String::new(), |t| {
                format!(" The bitrate fits your {:.1} Mb/s upload.", t.kbps / 1000.0)
            })
        };
        let server = if service.default_server().is_empty() {
            String::new()
        } else {
            format!("{} server, ", service.label())
        };
        let bars = if service.is_portrait() && width >= height {
            format!(
                " {} adds black bars to a landscape picture: add a vertical canvas to fill the screen.",
                service.label()
            )
        } else {
            String::new()
        };
        format!(
            "Clutch sets up the rest: {server}{encoder}, {kbps} kbps for {width} × {height} at {} fps.{upload}{bars} \
             Change any of it in More options.",
            fps.round()
        )
    }

    pub fn golive_pick(&mut self, index: i32) {
        let Some(w) = self.window() else { return };
        w.set_golive_platform(index);
        if let Some(service) = Self::golive_service(&w) {
            w.set_golive_auto(self.golive_auto_line(service).into());
            let name = self.account_name(service);
            w.set_golive_signin_label(golive_signin_label(service, name.as_deref()).into());
            let asks = service.default_server().is_empty();
            if asks && w.get_golive_server().is_empty() {
                // The one used last, if there is one.
                let last = self
                    .settings
                    .destinations
                    .iter()
                    .find(|d| d.stream.service == service)
                    .map_or("", |d| d.stream.server.as_str());
                w.set_golive_server(last.into());
            }
            w.set_golive_needs_server(asks);
        }
        if !w.get_golive_message_error() {
            w.set_golive_message(SharedString::new());
        }
    }

    /// Checks the key as it is typed and recognises the platform from it.
    pub fn golive_key_edited(&mut self, key: &str) {
        let Some(w) = self.window() else { return };
        let key = key.trim();
        if let Some(problem) = crate::golive::key_problem(Self::golive_service(&w), key) {
            w.set_golive_message(problem.into());
            w.set_golive_message_error(true);
            return;
        }
        w.set_golive_message_error(false);
        let found = Service::from_key(key).and_then(|s| {
            Service::PLATFORMS
                .iter()
                .position(|p| *p == s)
                .map(|i| (s, i))
        });
        match found {
            Some((service, i)) => {
                if w.get_golive_platform() != i as i32 {
                    self.golive_pick(i as i32);
                }
                w.set_golive_message(format!("Looks like a {} key", service.label()).into());
            }
            None => w.set_golive_message(SharedString::new()),
        }
    }

    pub fn golive_open_key_page(&mut self) {
        let Some(w) = self.window() else { return };
        let Some(url) = Self::golive_service(&w).and_then(Service::key_page) else {
            return;
        };
        if let Err(e) = crate::shell::open_url(url) {
            self.toast(format!("Couldn't open your browser: {e}"), true);
        }
    }

    /// Saves the platform as a destination (or updates the existing one) and goes live on it.
    pub fn golive_go(&mut self) {
        let Some(w) = self.window() else { return };
        let key = w.get_golive_key().trim().to_owned();
        let fail = |text: &str| {
            w.set_golive_message(text.into());
            w.set_golive_message_error(true);
        };
        if let Some(problem) = crate::golive::key_problem(Self::golive_service(&w), &key) {
            return fail(problem);
        }
        let service = Self::golive_service(&w)
            .or_else(|| Service::from_key(&key).filter(|s| Service::PLATFORMS.contains(s)));
        let Some(service) = service else {
            return fail("Pick where you stream first.");
        };
        let server = w.get_golive_server().trim().to_owned();
        let asks_server = service.default_server().is_empty();
        if asks_server && let Some(problem) = crate::golive::server_problem(&server) {
            return fail(problem);
        }
        if key.is_empty() {
            return fail("Paste your stream key to go live.");
        }
        let index = self.golive_destination(service);
        let dest = &mut self.settings.destinations[index];
        dest.enabled = true;
        dest.set_key(&key);
        if asks_server {
            dest.stream.server = server;
        }
        self.settings.save(&self.paths.settings());
        self.golive_signin = None;
        w.set_golive_open(false);
        w.set_golive_key(SharedString::new());
        let already_live = self.stream_dests.iter().any(|d| d.config == index);
        if self.stream.is_some() {
            if !already_live {
                self.start_destination(index, Vec::new());
            }
            self.update_outputs();
        } else {
            self.start_checked(PendingStart::Toggle, crate::confirm::Origin::Button);
        }
    }

    /// The destination the Go Live box uses for `service`: the one already pointing at it
    /// (rather than adding a twin), or a new one, off until the box goes live on it.
    fn golive_destination(&mut self, service: Service) -> usize {
        if let Some(i) = self
            .settings
            .destinations
            .iter()
            .position(|d| d.stream.service == service && !d.is_vertical_feed())
        {
            return i;
        }
        let (canvas, width, height, fps) = self.service_canvas(service);
        self.settings
            .destinations
            .push(crate::settings::DestinationConfig {
                name: service.label().into(),
                enabled: false,
                stream: estream_media::StreamSettings {
                    service,
                    server: service.default_server().into(),
                    canvas,
                    bitrate_kbps: self.golive_kbps(service, width, height, fps),
                    ..Default::default()
                },
                ..Default::default()
            });
        self.settings.save(&self.paths.settings());
        self.settings.destinations.len() - 1
    }

    /// The connected account's name for `service`, if any.
    fn account_name(&self, service: Service) -> Option<String> {
        match service {
            Service::Twitch => self.settings.twitch.as_ref().map(|a| a.login.clone()),
            Service::YouTube => self.settings.youtube.as_ref().map(|a| a.channel.clone()),
            Service::Kick => self.settings.kick.as_ref().map(|a| a.name.clone()),
            _ => None,
        }
    }

    /// The box's "Sign in with <platform>": fills the key from the account, signing in first
    /// when needed ([`Self::fill_empty_keys`] then fills it, and the box picks it up in
    /// [`Self::apply_stream_fill`]).
    pub fn golive_signin(&mut self) {
        let Some(w) = self.window() else { return };
        let Some(service) = Self::golive_service(&w) else {
            return;
        };
        let index = self.golive_destination(service);
        self.golive_signin = Some(index);
        w.set_golive_message_error(false);
        if self.account_name(service).is_some() {
            w.set_golive_message("Getting your stream key from your account…".into());
            self.fill_from_account(index);
            return;
        }
        w.set_golive_message(format!("Finish signing in to {}…", service.label()).into());
        match service {
            Service::Twitch => self.twitch_connect(),
            Service::YouTube => self.youtube_connect(false),
            Service::Kick => self.kick_connect(false),
            _ => {}
        }
    }

    /// The box's "More options": the full destination settings.
    pub fn golive_more(&mut self) {
        if let Some(w) = self.window() {
            w.set_golive_open(false);
        }
        self.open_stream_settings();
    }

    // ------------------------------------------------------------ canvases

    /// The canvas an output setting resolves to: the stored one, else the first.
    fn resolve_canvas(snapshot: &Project, wanted: Option<CanvasId>) -> Option<CanvasId> {
        wanted
            .filter(|c| snapshot.canvas(*c).is_some())
            .or_else(|| snapshot.canvases.first().map(|c| c.id))
    }

    /// Of `dests`, the ones (settings index) that stream a canvas taller than it is wide.
    fn portrait_dests(&self, dests: &[(usize, &crate::settings::DestinationConfig)]) -> Vec<usize> {
        let Some(snapshot) = self.engine.as_ref().map(|e| e.snapshot()) else {
            return Vec::new();
        };
        dests
            .iter()
            .filter(|(_, d)| {
                Self::resolve_canvas(&snapshot, d.stream.canvas)
                    .and_then(|c| snapshot.canvas(c))
                    .is_some_and(|c| c.height > c.width)
            })
            .map(|(i, _)| *i)
            .collect()
    }

    /// What `canvas` feeds ("Stream · Record"), and whether it is being streamed now.
    fn canvas_outputs(&self, snapshot: &Project, canvas: CanvasId) -> (String, bool) {
        let on = |wanted| Self::resolve_canvas(snapshot, wanted) == Some(canvas);
        let dests = &self.settings.destinations;
        let rec = &self.settings.recording;
        let mut tags = Vec::new();
        if dests.iter().any(|d| d.enabled && on(d.stream.canvas)) {
            tags.push("Stream");
        }
        if !rec.sources_only && (rec.all_canvases || on(rec.canvas)) {
            tags.push("Record");
        }
        if self.replay.is_some() && on(rec.canvas) {
            tags.push("Replay");
        }
        if self.vcam.is_some() && on(self.settings.vcam_canvas) {
            tags.push("Camera");
        }
        let live = self
            .stream_dests
            .iter()
            .any(|d| dests.get(d.config).is_some_and(|c| on(c.stream.canvas)));
        (tags.join(" · "), live)
    }

    fn refresh_canvases(&self, w: &AppWindow, snapshot: &Project) {
        let current = self.canvas_of(snapshot).map(|c| c.id);
        let several = snapshot.canvases.len() > 1;
        let tabs: Vec<CanvasTab> = snapshot
            .canvases
            .iter()
            .map(|c| {
                let fps = c.fps.as_f64();
                let fps = if (fps - fps.round()).abs() < 0.01 {
                    format!("{fps:.0}")
                } else {
                    format!("{fps:.2}")
                };
                let (outputs, live) = if several {
                    self.canvas_outputs(snapshot, c.id)
                } else {
                    (String::new(), false)
                };
                CanvasTab {
                    id: id_str(c.id),
                    name: c.name.clone().into(),
                    info: format!("{} × {} · {fps} fps", c.width, c.height).into(),
                    active: Some(c.id) == current,
                    outputs: outputs.into(),
                    live,
                    feeds_all: self.feeds_all(snapshot, c.id),
                    follows: c.follow_scenes,
                }
            })
            .collect();
        // Replacing the tabs closes an open tab menu, so only when they change.
        if !w.get_canvas_tabs().iter().eq(tabs.iter().cloned()) {
            w.set_canvas_tabs(ModelRc::new(VecModel::from(tabs)));
        }
        if w.get_canvas_sizes().row_count() == 0 {
            let mut presets = vec![SharedString::from("+ Add canvas…")];
            presets.extend(PRESETS.iter().map(|p| SharedString::from(p.label)));
            w.set_canvas_presets(ModelRc::new(VecModel::from(presets)));
            let sizes: Vec<SharedString> = PRESETS.iter().map(|p| p.label.into()).collect();
            w.set_canvas_sizes(ModelRc::new(VecModel::from(sizes)));
        }
    }

    /// Every destination and the recording already use `canvas`.
    fn feeds_all(&self, snapshot: &Project, canvas: CanvasId) -> bool {
        let on = |wanted| Self::resolve_canvas(snapshot, wanted) == Some(canvas);
        let rec = &self.settings.recording;
        !rec.all_canvases
            && on(rec.canvas)
            && self
                .settings
                .destinations
                .iter()
                .all(|d| on(d.stream.canvas))
    }

    /// A canvas tab's menu: "outputs", "follow" (switch scenes with other canvases),
    /// "duplicate" (`preset` < 0 keeps the size), "rename" or "remove".
    pub fn canvas_menu(&mut self, id: &str, action: &str, preset: i32) {
        match action {
            "outputs" => self.canvas_use_for_outputs(id),
            "duplicate" => self.canvas_duplicate(id, usize::try_from(preset).ok()),
            "follow" => self.canvas_toggle_follow(id),
            "rename" => {
                if let Some(w) = self.window() {
                    w.set_renaming_canvas(id.into());
                }
            }
            "remove" => self.canvas_remove(id),
            "settings" => self.canvas_settings_open(id),
            _ => {}
        }
    }

    /// Turns "Switch scenes with other canvases" on or off for a canvas (undoable).
    fn canvas_toggle_follow(&mut self, id: &str) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(canvas) = parse_id(id).map(CanvasId).and_then(|c| snapshot.canvas(c)) else {
            return;
        };
        let (cid, name, follow) = (canvas.id, canvas.name.clone(), !canvas.follow_scenes);
        if self.exec(Command::UpdateCanvas {
            canvas: cid,
            patch: estream_engine::CanvasPatch {
                follow_scenes: Some(follow),
                ..Default::default()
            },
        }) {
            self.toast(
                if follow {
                    format!("“{name}” switches to the same-named scene with the other canvases")
                } else {
                    format!("“{name}” switches scenes on its own")
                },
                false,
            );
        }
    }

    /// Opens Canvas settings for a canvas.
    fn canvas_settings_open(&mut self, id: &str) {
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(canvas) = parse_id(id).map(CanvasId).and_then(|c| snapshot.canvas(c)) else {
            return;
        };
        let sizes = canvas_sizes();
        let mut labels: Vec<SharedString> = sizes.iter().map(|s| s.label.clone()).collect();
        labels.push("Custom".into());
        w.set_canvas_size_choices(ModelRc::new(VecModel::from(sizes)));
        w.set_canvas_size_labels(ModelRc::new(VecModel::from(labels)));
        w.set_canvas_rates(ModelRc::new(VecModel::from(
            CANVAS_RATES
                .iter()
                .map(|(label, _)| SharedString::from(*label))
                .collect::<Vec<_>>(),
        )));
        self.canvas_bg = canvas
            .background_paint
            .clone()
            .unwrap_or(estream_core::Paint::solid(Rgba8 {
                a: 255,
                ..canvas.background
            }));
        self.canvas_bg_stop = 0;
        let mut form = CanvasForm {
            id: id_str(canvas.id),
            name: canvas.name.clone().into(),
            width: canvas.width as i32,
            height: canvas.height as i32,
            old_width: canvas.width as i32,
            old_height: canvas.height as i32,
            fps_index: CANVAS_RATES
                .iter()
                .position(|(_, r)| *r == canvas.fps)
                .map_or(-1, |i| i as i32),
            scale_items: true,
            locked: self.canvas_on_air(&snapshot, canvas.id),
            ..Default::default()
        };
        self.canvas_bg_into(&mut form);
        w.set_canvas_form(form);
        self.canvas_size_changed();
    }

    /// Shows the draft background (`self.canvas_bg`) in the Canvas settings form.
    fn canvas_bg_into(&self, form: &mut CanvasForm) {
        use estream_core::Paint;
        let paint = &self.canvas_bg;
        form.background_style = match paint {
            Paint::Solid { .. } => 0,
            Paint::Linear { .. } => 1,
            Paint::Radial { .. } => 2,
        };
        let c = paint.first_color();
        form.background = to_color(c);
        form.background_hex = hex(c).into();
        let mut row = PropRow {
            key: "canvas-background".into(),
            label: "Gradient".into(),
            kind: "gradient".into(),
            stop: self.canvas_bg_stop as i32,
            ..Default::default()
        };
        fill_gradient_row(&mut row, paint);
        form.background_gradient = row;
    }

    fn canvas_bg_changed(&mut self) {
        let Some(w) = self.window() else { return };
        let mut form = w.get_canvas_form();
        self.canvas_bg_into(&mut form);
        w.set_canvas_form(form);
    }

    /// Keeps the Size dropdown on the preset matching the typed size, or on Custom.
    pub fn canvas_size_changed(&mut self) {
        let Some(w) = self.window() else { return };
        let form = w.get_canvas_form();
        let sizes = canvas_sizes();
        let index = sizes
            .iter()
            .position(|s| s.width == form.width && s.height == form.height)
            .unwrap_or(sizes.len());
        w.set_canvas_size_index(index as i32);
    }

    pub fn canvas_background_color(&mut self, color: slint::Color) {
        self.canvas_bg = estream_core::Paint::solid(Rgba8 {
            a: 255,
            ..from_color(color)
        });
        self.canvas_bg_changed();
    }

    pub fn canvas_background_text(&mut self, text: &str) {
        match parse_hex_color(text) {
            Some(c) => self.canvas_background_color(to_color(c)),
            None => {
                self.toast("Type a color as #rrggbb".into(), true);
                self.canvas_bg_changed();
            }
        }
    }

    /// Solid color (0), linear (1) or radial (2) gradient. A gradient made from a solid color
    /// starts from it.
    pub fn canvas_background_style(&mut self, style: i32) {
        use estream_core::Paint;
        let c = self.canvas_bg.first_color();
        let gradient = if self.canvas_bg.is_gradient() {
            self.canvas_bg.clone()
        } else {
            let accent = Rgba8::new(108, 140, 255, 255);
            Paint::linear(c, if c == accent { Rgba8::BLACK } else { accent })
        };
        self.canvas_bg = match style {
            1 => gradient.to_linear(),
            2 => gradient.to_radial(),
            _ => Paint::solid(c),
        };
        self.canvas_bg_stop = 0;
        self.canvas_bg_changed();
    }

    pub fn canvas_background_gradient(&mut self, action: &str, index: i32, value: f32) {
        let mut stop = self.canvas_bg_stop;
        match edit_gradient(&mut self.canvas_bg, &mut stop, action, index, value) {
            Ok(_) => self.canvas_bg_stop = stop,
            Err(e) => self.toast(e, true),
        }
        self.canvas_bg_changed();
    }

    pub fn canvas_background_gradient_color(&mut self, index: i32, color: slint::Color) {
        self.canvas_bg_stop = set_stop_color(&mut self.canvas_bg, index, from_color(color));
        self.canvas_bg_changed();
    }

    pub fn canvas_background_gradient_text(&mut self, index: i32, text: &str) {
        match parse_hex_color(text) {
            Some(c) => self.canvas_background_gradient_color(index, to_color(c)),
            None => self.toast("Use a color like #ff8800 or #ff880080".into(), true),
        }
    }

    pub fn canvas_settings_cancel(&mut self) {
        self.close_canvas_picker();
        if let Some(w) = self.window() {
            w.set_canvas_form(CanvasForm::default());
        }
    }

    /// Closes the color picker if it edits the Canvas settings being closed.
    fn close_canvas_picker(&mut self) {
        if self.picker.as_ref().is_some_and(|p| {
            matches!(
                p.target,
                PickerTarget::CanvasBg | PickerTarget::CanvasStop(_)
            )
        }) {
            self.picker_close();
        }
    }

    /// Applies Canvas settings as one undo step, scaling the items when asked.
    pub fn canvas_settings_apply(&mut self) {
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let form = w.get_canvas_form();
        let Some(canvas) = parse_id(&form.id)
            .map(CanvasId)
            .and_then(|c| snapshot.canvas(c))
        else {
            self.canvas_settings_cancel();
            return;
        };
        // A typed solid color that wasn't confirmed with Enter still counts.
        if !self.canvas_bg.is_gradient()
            && let Some(c) = parse_hex_color(&form.background_hex)
        {
            self.canvas_bg = estream_core::Paint::solid(Rgba8 { a: 255, ..c });
        }
        let locked = self.canvas_on_air(&snapshot, canvas.id);
        let (width, height, fps) = if locked {
            (canvas.width, canvas.height, canvas.fps)
        } else {
            let even = |v: i32| (v.clamp(128, 4096) as u32) & !1;
            let fps = usize::try_from(form.fps_index)
                .ok()
                .and_then(|i| CANVAS_RATES.get(i))
                .map_or(canvas.fps, |(_, r)| *r);
            (even(form.width), even(form.height), fps)
        };
        let name = form.name.trim().to_owned();
        let current = canvas
            .background_paint
            .clone()
            .unwrap_or(estream_core::Paint::solid(canvas.background));
        let background = self.canvas_bg.normalized();
        let patch = estream_engine::CanvasPatch {
            name: (!name.is_empty() && name != canvas.name).then_some(name),
            width: (width != canvas.width).then_some(width),
            height: (height != canvas.height).then_some(height),
            fps: (fps != canvas.fps).then_some(fps),
            background: None,
            background_paint: (background != current).then_some(background),
            follow_scenes: None,
        };
        let mut commands = Vec::new();
        if patch != estream_engine::CanvasPatch::default() {
            commands.push(Command::UpdateCanvas {
                canvas: canvas.id,
                patch,
            });
        }
        let resized = (width, height) != (canvas.width, canvas.height);
        if form.scale_items && resized {
            let ratio = Vec2::new(
                width as f32 / canvas.width as f32,
                height as f32 / canvas.height as f32,
            );
            commands.extend(scale_items(&snapshot, canvas.id, ratio));
        }
        let name = canvas.name.clone();
        if commands.is_empty() || self.exec(Command::Batch { commands }) {
            self.close_canvas_picker();
            w.set_canvas_form(CanvasForm::default());
            if resized {
                self.toast(
                    format!("“{name}” is now {width} × {height} — Ctrl+Z to undo"),
                    false,
                );
            }
            self.refresh();
        }
    }

    /// Points every destination, the recording and the replay buffer at a canvas.
    fn canvas_use_for_outputs(&mut self, id: &str) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(canvas) = parse_id(id).map(CanvasId).and_then(|c| snapshot.canvas(c)) else {
            return;
        };
        let (cid, name) = (canvas.id, canvas.name.clone());
        for d in &mut self.settings.destinations {
            d.stream.canvas = Some(cid);
        }
        self.settings.recording.canvas = Some(cid);
        self.settings.recording.all_canvases = false;
        self.settings.save(&self.paths.settings());
        let running = self.stream.is_some() || self.recording.is_some() || self.replay.is_some();
        self.toast(
            if running {
                format!("Streams and recordings use “{name}” from the next time they start")
            } else {
                format!("Streams and recordings use “{name}”")
            },
            false,
        );
        self.refresh_settings_form();
        self.refresh();
    }

    /// Copies a canvas with all its scenes, at its own size (`preset` None) or a preset's,
    /// and selects the copy. One undo step.
    fn canvas_duplicate(&mut self, id: &str, preset: Option<usize>) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(from) = parse_id(id).map(CanvasId).and_then(|c| snapshot.canvas(c)) else {
            return;
        };
        let (width, height, fps) = match preset.and_then(|i| PRESETS.get(i)) {
            Some(p) => (p.width, p.height, p.fps),
            None => (from.width, from.height, from.fps),
        };
        let base = if (width, height) == (from.width, from.height) {
            format!("{} copy", from.name)
        } else {
            format!("{} {width} × {height}", from.name)
        };
        let name = unique_name(&base, snapshot.canvases.iter().map(|c| c.name.as_str()));
        let mut canvas = estream_project::Canvas::new(name.clone(), width, height, fps);
        canvas.background = from.background;
        let cid = canvas.id;
        let index = snapshot
            .canvases
            .iter()
            .position(|c| c.id == from.id)
            .map_or(usize::MAX, |i| i + 1);
        let size = |w: u32, h: u32| Vec2::new(w as f32, h as f32);
        let (old, new) = (size(from.width, from.height), size(width, height));
        let mut commands = vec![Command::AddCanvas { canvas, index }];
        let mut active = None;
        for scene in snapshot.scenes_of(from.id) {
            let copy = rescaled_scene(scene, scene.name.clone(), cid, old, new);
            if active.is_none() || from.active_scene == Some(scene.id) {
                active = Some(copy.id);
            }
            commands.push(Command::AddScene {
                scene: copy,
                index: usize::MAX,
            });
        }
        commands.push(Command::SetActiveScene {
            canvas: cid,
            scene: active,
        });
        if self.exec(Command::Batch { commands }) {
            self.toast(format!("Added {name} — Ctrl+Z to undo"), false);
            self.canvas_select(&id_str(cid));
        }
    }

    /// Copies a scene to another canvas, scaled to its size.
    pub fn scene_copy_to(&mut self, scene: &str, canvas: &str) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(scene) = parse_id(scene).and_then(|u| snapshot.scene(SceneId(u))) else {
            return;
        };
        let (Some(from), Some(to)) = (
            snapshot.canvas(scene.canvas),
            parse_id(canvas)
                .map(CanvasId)
                .and_then(|c| snapshot.canvas(c)),
        ) else {
            return;
        };
        if from.id == to.id {
            return;
        }
        let name = unique_name(
            &scene.name,
            snapshot.scenes_of(to.id).map(|s| s.name.as_str()),
        );
        let size = |c: &estream_project::Canvas| Vec2::new(c.width as f32, c.height as f32);
        let copy = rescaled_scene(scene, name.clone(), to.id, size(from), size(to));
        let (tid, tname) = (to.id, to.name.clone());
        // Only shown at once on a canvas nothing is streaming or recording.
        let on_air = self.canvas_on_air(&snapshot, tid);
        let id = copy.id;
        let mut commands = vec![Command::AddScene {
            scene: copy,
            index: usize::MAX,
        }];
        if !on_air && !self.studio {
            commands.push(Command::SetActiveScene {
                canvas: tid,
                scene: Some(id),
            });
        }
        if self.exec(Command::Batch { commands }) {
            self.canvas_select(&id_str(tid));
            if self.studio {
                self.show_in_preview(tid, id);
            }
            self.toast(format!("Copied “{name}” to {tname}"), false);
        }
    }

    /// Some hardware H.264 encoders refuse frames taller than 2304 pixels (for example a
    /// 2160 × 3840 vertical canvas). When an output's encoder failed to start on such a canvas,
    /// this is the advice to add to its error. Other problems (a missing stream key, a bad
    /// server) get no hint.
    fn tall_canvas_hint(
        &self,
        error: &estream_media::MediaError,
        wanted: &[Option<CanvasId>],
    ) -> &'static str {
        use estream_media::MediaError;
        if !matches!(error, MediaError::NoEncoder(_) | MediaError::Ffmpeg(_)) {
            return "";
        }
        let Some(engine) = &self.engine else {
            return "";
        };
        let snapshot = engine.snapshot();
        let tall = wanted.iter().any(|w| {
            Self::resolve_canvas(&snapshot, *w)
                .and_then(|c| snapshot.canvas(c))
                .is_some_and(|c| c.height > 2304)
        });
        if tall {
            "\nTry HEVC or AV1, or a 1440 × 2560 canvas."
        } else {
            ""
        }
    }

    /// [`Self::tall_canvas_hint`] for the recording and replay buffer.
    fn recording_canvas_hint(&self, error: &estream_media::MediaError) -> &'static str {
        let rec = &self.settings.recording;
        if rec.all_canvases {
            let Some(engine) = &self.engine else {
                return "";
            };
            let all: Vec<_> = engine
                .snapshot()
                .canvases
                .iter()
                .map(|c| Some(c.id))
                .collect();
            self.tall_canvas_hint(error, &all)
        } else {
            self.tall_canvas_hint(error, &[rec.canvas])
        }
    }

    /// A running stream, recording, replay buffer or virtual camera shows `canvas`.
    fn canvas_on_air(&self, snapshot: &Project, canvas: CanvasId) -> bool {
        let on = |wanted| Self::resolve_canvas(snapshot, wanted) == Some(canvas);
        let rec = &self.settings.recording;
        self.stream_dests.iter().any(|d| {
            self.settings
                .destinations
                .get(d.config)
                .is_some_and(|c| on(c.stream.canvas))
        }) || ((self.recording.is_some() || self.replay.is_some())
            && (rec.all_canvases || on(rec.canvas)))
            || (self.vcam.is_some() && on(self.settings.vcam_canvas))
    }

    /// Switches the canvas shown and edited in the studio.
    pub fn canvas_select(&mut self, id: &str) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(new) = parse_id(id)
            .map(CanvasId)
            .filter(|c| snapshot.canvas(*c).is_some())
        else {
            return;
        };
        let old = self.canvas_of(&snapshot).map(|c| c.id);
        if old == Some(new) {
            return;
        }
        if self.studio {
            // The Preview follows the canvas being edited.
            if let Some(old) = old {
                engine.set_preview_scene(old, None);
            }
            self.preview_scene = snapshot.canvas(new).and_then(|c| c.active_scene);
            engine.set_preview_scene(new, self.preview_scene);
        }
        self.current_canvas = Some(new);
        self.selection = None;
        self.drag = None;
        self.last_sequence = 0;
        self.last_preview_sequence = 0;
        self.refresh();
    }

    /// Adds a canvas from preset `index` with one empty scene, and selects it.
    pub fn canvas_add(&mut self, index: i32) {
        let Some(preset) = PRESETS.get(index.max(0) as usize) else {
            return;
        };
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let base = if preset.height > preset.width {
            "Vertical"
        } else if preset.height == preset.width {
            "Square"
        } else if presets::is_wide(preset.width, preset.height) {
            "Ultrawide"
        } else {
            "Canvas"
        };
        let name = unique_name(base, snapshot.canvases.iter().map(|c| c.name.as_str()));
        let canvas =
            estream_project::Canvas::new(name.clone(), preset.width, preset.height, preset.fps);
        let id = canvas.id;
        let scene = Scene::new(format!("{name} scene"), id);
        let scene_id = scene.id;
        if self.exec(Command::Batch {
            commands: vec![
                Command::AddCanvas {
                    canvas,
                    index: usize::MAX,
                },
                Command::AddScene {
                    scene,
                    index: usize::MAX,
                },
                Command::SetActiveScene {
                    canvas: id,
                    scene: Some(scene_id),
                },
            ],
        }) {
            self.toast(
                format!("Added {name} ({} × {})", preset.width, preset.height),
                false,
            );
            self.canvas_select(&id_str(id));
        }
    }

    pub fn canvas_remove(&mut self, id: &str) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        if snapshot.canvases.len() < 2 {
            self.toast("A collection needs at least one canvas".into(), true);
            return;
        }
        let Some(canvas) = parse_id(id).map(CanvasId).and_then(|c| snapshot.canvas(c)) else {
            return;
        };
        let (cid, name) = (canvas.id, canvas.name.clone());
        if self.studio {
            engine.set_preview_scene(cid, None);
        }
        if self.exec(Command::delete_canvas(&snapshot, cid)) {
            if self.current_canvas == Some(cid) {
                self.current_canvas = None;
                self.selection = None;
                self.last_sequence = 0;
            }
            self.toast(format!("Removed “{name}” — Ctrl+Z to undo"), false);
            self.refresh();
        }
    }

    pub fn canvas_rename(&mut self, id: &str, name: &str) {
        let name = name.trim();
        let Some(canvas) = parse_id(id).map(CanvasId) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        self.exec(Command::UpdateCanvas {
            canvas,
            patch: estream_engine::CanvasPatch {
                name: Some(name.to_owned()),
                ..Default::default()
            },
        });
    }

    // ------------------------------------------------------------ studio mode & transitions

    fn toggle_studio(&mut self) {
        let Some((snapshot, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        self.studio = !self.studio;
        self.selection = None;
        self.last_sequence = 0;
        self.last_preview_sequence = 0;
        let program = snapshot.canvas(canvas).and_then(|c| c.active_scene);
        if let Some(engine) = &self.engine {
            if self.studio {
                // Start by preparing a copy of what's on air.
                self.preview_scene = self
                    .preview_scene
                    .filter(|id| snapshot.scene(*id).is_some())
                    .or(program);
                engine.set_preview_scene(canvas, self.preview_scene);
            } else {
                engine.set_preview_scene(canvas, None);
            }
        }
        if let Some(w) = self.window() {
            w.set_studio_mode(self.studio);
        }
        self.refresh();
    }

    /// Studio mode: send the Preview to Program ("go" = chosen transition, "cut", "fade").
    pub fn studio_go(&mut self, mode: &str) {
        if !self.studio {
            self.toast("Turn on studio mode to use Preview / Program".into(), false);
            return;
        }
        let Some((snapshot, canvas, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(scene) = self.preview_scene else {
            return;
        };
        let transition = match mode {
            "cut" => Some(estream_project::Transition {
                sound: snapshot.transition.sound,
                ..estream_project::Transition::CUT
            }),
            "fade" => Some(estream_project::Transition {
                kind: estream_project::TransitionKind::Fade,
                duration_ms: snapshot.transition.duration_ms.max(100),
                moves: snapshot.transition.moves,
                sound: snapshot.transition.sound,
            }),
            _ => None,
        };
        if let Some(engine) = &self.engine
            && let Err(e) = engine.transition_to(canvas, scene, transition)
        {
            self.toast(e.to_string(), true);
        }
    }

    /// Transition picker state for the UI.
    fn refresh_transition(&self, w: &AppWindow, snapshot: &Project) {
        use estream_project::{Direction, TransitionKind as K};
        let t = &snapshot.transition;
        let (kind, direction) = match &t.kind {
            K::Cut => (0, None),
            K::Fade => (1, None),
            K::FadeToColor { .. } => (2, None),
            K::Slide { direction } => (3, Some(*direction)),
            K::Swipe { direction } => (4, Some(*direction)),
            K::Wipe { direction, .. } => (5, Some(*direction)),
            K::Shader { .. } => (6, None),
            K::Stinger { .. } => (7, None),
        };
        w.set_transition_kind(kind);
        w.set_transition_direction(
            direction
                .and_then(|d| Direction::ALL.iter().position(|x| *x == d))
                .unwrap_or(0) as i32,
        );
        w.set_transition_duration(t.duration_ms as f32);
        let (file, point) = match &t.kind {
            K::Stinger { file, point_ms } => (
                std::path::Path::new(file)
                    .file_name()
                    .map_or(file.clone(), |n| n.to_string_lossy().into_owned()),
                *point_ms as f32,
            ),
            _ => (String::new(), 0.0),
        };
        w.set_transition_file(file.into());
        w.set_transition_point(point);
        w.set_transition_moves(t.moves.is_some());
        let moves = t.moves.unwrap_or_default();
        w.set_transition_move_ease(
            estream_project::Ease::ALL
                .iter()
                .position(|e| *e == moves.ease)
                .unwrap_or(0) as i32,
        );
        w.set_transition_move_curved(moves.curved);
        w.set_transition_sound(t.sound.is_some());
        w.set_transition_sound_ms(
            t.sound
                .and_then(|s| s.length_ms)
                .map_or(0.0, |ms| ms as f32),
        );
        w.set_transition_label(
            if t.is_instant() {
                "Cut".to_owned()
            } else {
                format!("{} · {} ms", t.kind.label(), t.duration_ms)
            }
            .into(),
        );
        w.set_studio_mode(self.studio);
    }

    /// Changes the program transition (undoable).
    pub fn transition_set(&mut self, field: &str, value: f32) {
        use estream_project::{Direction, Transition, TransitionKind as K};
        let Some(engine) = &self.engine else { return };
        let current = engine.snapshot().transition.clone();
        let direction = match &current.kind {
            K::Slide { direction } | K::Swipe { direction } | K::Wipe { direction, .. } => {
                *direction
            }
            _ => Direction::Left,
        };
        let i = value.round().max(0.0) as usize;
        let transition = match field {
            "kind" => {
                let kind = match i {
                    0 => K::Cut,
                    1 => K::Fade,
                    2 => K::FadeToColor {
                        color: estream_core::Rgba8::BLACK,
                    },
                    3 => K::Slide { direction },
                    4 => K::Swipe { direction },
                    5 => K::Wipe {
                        direction,
                        softness: 0.1,
                    },
                    7 => {
                        // Stinger: keep the current video, or ask for one.
                        if !matches!(current.kind, K::Stinger { .. }) {
                            self.choose_stinger();
                        }
                        return;
                    }
                    _ => {
                        // Custom shader: keep the current code if there is one.
                        if !matches!(current.kind, K::Shader { .. }) {
                            self.open_shader_editor();
                        }
                        return;
                    }
                };
                Transition {
                    kind,
                    duration_ms: if current.duration_ms == 0 {
                        300
                    } else {
                        current.duration_ms
                    },
                    moves: current.moves,
                    sound: current.sound,
                }
            }
            "duration" => Transition {
                duration_ms: value.clamp(50.0, 10_000.0) as u32,
                ..current.clone()
            },
            "point" => match current.kind.clone() {
                K::Stinger { file, .. } => Transition {
                    kind: K::Stinger {
                        file,
                        point_ms: value.clamp(0.0, current.duration_ms as f32) as u32,
                    },
                    ..current.clone()
                },
                _ => return,
            },
            "stinger-file" => {
                self.choose_stinger();
                return;
            }
            "sound" => Transition {
                sound: (value > 0.5).then(|| current.sound.unwrap_or_default()),
                ..current.clone()
            },
            "sound-own" | "sound-ms" => {
                let own = match field {
                    "sound-own" if value > 0.5 => Some(
                        current
                            .sound
                            .and_then(|s| s.length_ms)
                            .unwrap_or(current.duration_ms.max(500)),
                    ),
                    "sound-own" => None,
                    _ => Some(value.clamp(50.0, 10_000.0) as u32),
                };
                Transition {
                    sound: Some(estream_project::SoundFade { length_ms: own }),
                    ..current.clone()
                }
            }
            "moves" => Transition {
                moves: (value > 0.5).then(|| current.moves.unwrap_or_default()),
                ..current.clone()
            },
            "move-ease" | "move-curved" => {
                let mut moves = current.moves.unwrap_or_default();
                if field == "move-ease" {
                    moves.ease = estream_project::Ease::ALL
                        .get(i)
                        .copied()
                        .unwrap_or_default();
                } else {
                    moves.curved = value > 0.5;
                }
                Transition {
                    moves: Some(moves),
                    ..current.clone()
                }
            }
            "direction" => {
                let d = Direction::ALL.get(i).copied().unwrap_or_default();
                let kind = match current.kind.clone() {
                    K::Slide { .. } => K::Slide { direction: d },
                    K::Swipe { .. } => K::Swipe { direction: d },
                    K::Wipe { softness, .. } => K::Wipe {
                        direction: d,
                        softness,
                    },
                    other => other,
                };
                Transition {
                    kind,
                    ..current.clone()
                }
            }
            _ => return,
        };
        if transition != current {
            self.exec(Command::SetTransition { transition });
        }
    }

    /// Picks a stinger video and makes it the transition (switching halfway by default).
    fn choose_stinger(&mut self) {
        use estream_project::{Transition, TransitionKind as K};
        let Some(path) = crate::file_dialog::new()
            .set_title("Stinger video (with transparency)")
            .add_filter("Video", estream_media::player::VIDEO_EXTENSIONS)
            .pick_file()
        else {
            return;
        };
        let Some(engine) = &self.engine else { return };
        let current = engine.snapshot().transition.clone();
        let duration_ms = match current.duration_ms {
            d if d >= 500 => d,
            _ => 1500,
        };
        let point_ms = match current.kind {
            K::Stinger { point_ms, .. } => point_ms.min(duration_ms),
            _ => duration_ms / 2,
        };
        self.exec(Command::SetTransition {
            transition: Transition {
                kind: K::Stinger {
                    file: path.to_string_lossy().into_owned(),
                    point_ms,
                },
                duration_ms,
                moves: current.moves,
                sound: current.sound,
            },
        });
    }

    fn open_shader_editor(&mut self) {
        let Some(engine) = &self.engine else { return };
        let code = match &engine.snapshot().transition.kind {
            estream_project::TransitionKind::Shader { code } => code.clone(),
            _ => estream_gpu::EXAMPLE_CUSTOM_TRANSITION.to_owned(),
        };
        self.shader_target = ShaderTarget::Transition;
        self.show_shader_dialog("Custom transition shader", TRANSITION_SHADER_HELP, code);
    }

    fn show_shader_dialog(&self, title: &str, help: &str, code: String) {
        if let Some(w) = self.window() {
            w.set_shader_title(title.into());
            w.set_shader_help(help.into());
            w.set_shader_code(code.into());
            w.set_shader_error("".into());
            w.set_shader_open(true);
        }
    }

    pub fn shader_example(&mut self) {
        let example = match self.shader_target {
            ShaderTarget::Transition => estream_gpu::EXAMPLE_CUSTOM_TRANSITION,
            ShaderTarget::Filter(..) => estream_gpu::EXAMPLE_CUSTOM_FILTER,
        };
        if let Some(w) = self.window() {
            w.set_shader_code(example.into());
            w.set_shader_error("".into());
        }
    }

    /// Validates and applies the shader being edited; errors stay in the dialog.
    pub fn shader_apply(&mut self, code: &str) {
        let Some(engine) = &self.engine else { return };
        let (command, done) = match &self.shader_target {
            ShaderTarget::Transition => {
                let duration_ms = match engine.snapshot().transition.duration_ms {
                    0 => 800,
                    d => d,
                };
                let moves = engine.snapshot().transition.moves;
                let sound = engine.snapshot().transition.sound;
                let transition = estream_project::Transition {
                    kind: estream_project::TransitionKind::Shader {
                        code: code.to_owned(),
                    },
                    duration_ms,
                    moves,
                    sound,
                };
                (
                    Command::SetTransition { transition },
                    "Custom transition applied",
                )
            }
            ShaderTarget::Filter(source, id) => {
                let Some(def) = engine.snapshot().source(*source).cloned() else {
                    return;
                };
                let mut filters = def.filters.clone();
                let Some(f) = filters.iter_mut().find(|f| &f.id == id) else {
                    return;
                };
                if !f.settings.is_object() {
                    f.settings = serde_json::json!({});
                }
                f.settings["code"] = serde_json::Value::from(code);
                (
                    Command::SetSourceFilters {
                        source: *source,
                        filters,
                    },
                    "Custom filter applied",
                )
            }
        };
        let result = engine.execute(command);
        let Some(w) = self.window() else { return };
        match result {
            Ok(_) => {
                w.set_shader_open(false);
                self.toast(done.into(), false);
                self.refresh();
            }
            Err(e) => {
                // Keep the user's text in the editor and show what to fix.
                let message = match e {
                    estream_engine::EngineError::Command(
                        estream_engine::CommandError::Invalid(message),
                    ) => message,
                    other => other.to_string(),
                };
                w.set_shader_code(code.into());
                w.set_shader_error(message.into());
            }
        }
    }

    /// Go Live on every enabled destination, or end the stream everywhere. From a hotkey, macro,
    /// the command palette or remote control: the remembered stream details are used without
    /// asking.
    fn toggle_stream(&mut self) {
        let Some(engine) = &self.engine else { return };
        if let Some(stream) = self.stream.take() {
            stream.stop_in_background(engine);
            self.stream_dests.clear();
            self.end_arm.clear();
            self.drop_unused_broadcast();
            if self.rumble_sending.take().is_some() {
                self.rumble_ended();
            } else {
                self.toast("Stream ended".into(), false);
            }
            self.update_outputs();
            return;
        }
        self.go_live(false);
    }

    /// Ends the stream from inside the app: a button needs a second click, a key or the
    /// palette a second press; macros, the remote API and MCP end it at once.
    fn request_end_stream(&mut self, origin: crate::confirm::Origin) {
        if self.stream.is_none() {
            return;
        }
        if self.end_arm.press(origin, Instant::now()) {
            self.toggle_stream();
        } else if origin == crate::confirm::Origin::Key {
            self.toast("Press again to end the stream".into(), false);
        }
        self.sync_end_armed();
    }

    /// The "Click again to end" and "Click again to stop" labels.
    fn sync_end_armed(&mut self) {
        let now = Instant::now();
        self.end_arm.expire(now);
        self.record_arm.expire(now);
        let armed = self.stream.is_some() && self.end_arm.button_armed(now);
        let record_armed = self.recording.is_some() && self.record_arm.button_armed(now);
        if let Some(w) = self.window() {
            if w.get_end_armed() != armed {
                w.set_end_armed(armed);
            }
            if w.get_record_armed() != record_armed {
                w.set_record_armed(record_armed);
            }
        }
    }

    /// Stops the recording from inside the app, with the same two steps as ending a stream.
    fn request_stop_recording(&mut self, origin: crate::confirm::Origin) {
        if self.recording.is_none() {
            return;
        }
        if self.record_arm.press(origin, Instant::now()) {
            self.toggle_recording();
        } else if origin == crate::confirm::Origin::Key {
            self.toast("Press again to stop recording".into(), false);
        }
        self.sync_end_armed();
    }

    /// The Go Live button: ends the stream, or opens the Go live window (unless the user chose
    /// to go live without asking).
    pub fn go_live_clicked(&mut self) {
        if self.stream.is_some() {
            self.request_end_stream(crate::confirm::Origin::Button);
        } else {
            self.start_checked(
                PendingStart::GoLive {
                    ask: self.settings.ask_details,
                },
                crate::confirm::Origin::Button,
            );
        }
    }

    /// Starts the stream, first asking "Go live anyway?" when something viewers would miss is
    /// wrong. Macros, the remote API and MCP (`Origin::Now`) start without asking, and so does
    /// a start with no destination yet: the Go Live box checks once one is chosen.
    fn start_checked(&mut self, start: PendingStart, origin: crate::confirm::Origin) {
        let check = origin != crate::confirm::Origin::Now
            && !self.settings.enabled_destinations().is_empty();
        if check && let Some(w) = self.window() {
            let mut missing = self.program_problems();
            missing.extend(self.program_cameras_off());
            let mut problems = prelive_problems(&missing, w.get_mic_state());
            let overload = self.encode_context().warning(&self.settings);
            w.set_prelive_optimize(overload.is_some());
            problems.extend(overload);
            problems.extend(self.bare_twins.iter().map(crate::avatar::twin_warning));
            if !problems.is_empty() {
                w.set_prelive_problems(ModelRc::new(VecModel::from(
                    problems
                        .into_iter()
                        .map(SharedString::from)
                        .collect::<Vec<_>>(),
                )));
                w.set_prelive_open(true);
                self.pending_start = Some(start);
                return;
            }
        }
        self.run_start(start);
    }

    fn run_start(&mut self, start: PendingStart) {
        match start {
            PendingStart::GoLive { ask } => self.go_live(ask),
            PendingStart::Toggle => self.toggle_stream(),
        }
    }

    /// "Go live anyway?": `go` starts the held-back stream, otherwise it's dropped.
    pub fn prelive_answer(&mut self, go: bool) {
        if let Some(w) = self.window() {
            w.set_prelive_open(false);
        }
        if let Some(start) = self.pending_start.take()
            && go
            && self.stream.is_none()
        {
            self.run_start(start);
        }
    }

    /// The check's Optimize button: shows what would make the encodes fit, instead of going live.
    pub fn prelive_optimize(&mut self) {
        self.prelive_answer(false);
        self.finish_optimize();
        self.perf_ticked.clear();
        self.refresh_settings_form();
        if let Some(w) = self.window() {
            w.set_settings_page(0);
            w.set_settings_open(true);
        }
    }

    /// Sets up each connected platform's stream details, then starts the video: in the Go live
    /// window (`ask`), or with the remembered details.
    fn go_live(&mut self, ask: bool) {
        let enabled = self.settings.enabled_destinations();
        if enabled.is_empty() {
            self.open_golive();
            return;
        }
        if self.details.is_some() {
            // Already setting up; the window (or the toast) says so.
            self.show_details();
            return;
        }
        let dests: Vec<(usize, &crate::settings::DestinationConfig)> = enabled
            .iter()
            .map(|(i, _)| (*i, &self.settings.destinations[*i]))
            .collect();
        let sessions = self.golive_sessions();
        let setup = self.collection_name();
        let set = self.settings.chosen_set(&setup);
        self.details_set_name.clear();
        let portrait = self.portrait_dests(&dests);
        let mut window = if ask {
            crate::golive::Window::open(&dests, sessions, &setup, &set)
        } else {
            crate::golive::Window::remembered(&dests, sessions, &setup, &set)
        };
        window.set_portrait(portrait);
        if !window.has_sections() {
            self.start_stream(&[], Vec::new());
            return;
        }
        self.details_shown = ask;
        self.details_only.clear();
        self.details = Some(window);
        if ask {
            self.show_details();
        } else {
            self.toast("Setting up your stream details…".into(), false);
        }
    }

    fn golive_sessions(&self) -> crate::golive::Sessions {
        crate::golive::Sessions {
            youtube: self.youtube.clone(),
            twitch: self.twitch.clone(),
            kick: self.kick.clone(),
        }
    }

    /// Starts the video on every enabled destination except `skip` (settings indices), and says
    /// what was set up on each platform (`lines`).
    fn start_stream(&mut self, skip: &[usize], lines: Vec<String>) {
        // A running upload test would take the stream's upload: stop it.
        self.upload_test = None;
        let Some(engine) = &self.engine else { return };
        let enabled: Vec<_> = self
            .settings
            .enabled_destinations()
            .into_iter()
            .filter(|(i, _)| !skip.contains(i))
            .collect();
        if enabled.is_empty() {
            self.toast("Nothing to go live on".into(), true);
            return;
        }
        let dests: Vec<_> = enabled.iter().map(|(_, d)| d.clone()).collect();
        match estream_media::MultiStream::start(engine, &dests) {
            Ok(stream) => {
                let names: Vec<&str> = dests.iter().map(|d| d.name.as_str()).collect();
                let mut text = format!("Going live on {}", names.join(", "));
                // With several canvases, say which one goes out.
                let snapshot = engine.snapshot();
                if snapshot.canvases.len() > 1 {
                    let mut shown: Vec<String> = Vec::new();
                    for d in &dests {
                        if let Some(c) = Self::resolve_canvas(&snapshot, d.settings.canvas)
                            .and_then(|c| snapshot.canvas(c))
                        {
                            let line = format!("“{}” ({} × {})", c.name, c.width, c.height);
                            if !shown.contains(&line) {
                                shown.push(line);
                            }
                        }
                    }
                    text.push_str(&format!("\nCanvas: {}", shown.join(", ")));
                }
                for line in lines {
                    text.push('\n');
                    text.push_str(&line);
                }
                self.toast(text, false);
                self.stream_dests = enabled.iter().map(|(i, _)| LiveDest::new(*i)).collect();
                self.stream = Some(stream);
            }
            Err(e) => {
                let wanted: Vec<_> = dests.iter().map(|d| d.settings.canvas).collect();
                let hint = self.tall_canvas_hint(&e, &wanted);
                self.toast(format!("Couldn't go live: {e}{hint}"), true);
                self.open_stream_settings();
            }
        }
        self.update_outputs();
    }

    /// Live panel's Edit details: the Go live window for the platforms being streamed to,
    /// saving without reconnecting. While offline, Stream details: the window for the enabled
    /// destinations, saving the details in the open setup without going live.
    pub fn edit_details(&mut self) {
        if self.details.is_some() {
            self.show_details();
            return;
        }
        let window = if self.stream.is_some() {
            let dests: Vec<(usize, &crate::settings::DestinationConfig)> = self
                .stream_dests
                .iter()
                .filter_map(|d| Some((d.config, self.settings.destinations.get(d.config)?)))
                .collect();
            crate::golive::Window::edit_live(&dests, self.golive_sessions())
        } else {
            let dests: Vec<(usize, &crate::settings::DestinationConfig)> = self
                .settings
                .enabled_destinations()
                .iter()
                .map(|(i, _)| (*i, &self.settings.destinations[*i]))
                .collect();
            let setup = self.collection_name();
            let set = self.settings.chosen_set(&setup);
            let mut window =
                crate::golive::Window::saving(&dests, self.golive_sessions(), &setup, &set);
            window.set_portrait(self.portrait_dests(&dests));
            window
        };
        self.details_set_name.clear();
        if !window.has_sections() {
            self.toast(
                "Connect YouTube, Twitch or Kick in Settings → Stream to change your stream details from Clutch"
                    .into(),
                false,
            );
            return;
        }
        self.details_shown = true;
        self.details_only.clear();
        self.details = Some(window);
        self.show_details();
    }

    // ------------------------------------------------------------ sharing

    /// The destinations of the running stream, with their index in the settings; when not
    /// streaming (a webhook test), the ones Go Live would stream to.
    fn streamed_destinations(&self) -> Vec<(usize, &crate::settings::DestinationConfig)> {
        if self.stream_dests.is_empty() {
            return self
                .settings
                .destinations
                .iter()
                .enumerate()
                .filter(|(_, d)| d.enabled)
                .collect();
        }
        self.stream_dests
            .iter()
            .filter_map(|d| Some((d.config, self.settings.destinations.get(d.config)?)))
            .collect()
    }

    /// Watch links of the streamed destinations, and what's missing for the others, leaving
    /// out the destinations in `leave_out`.
    fn collect_share_links(&self, leave_out: &[usize]) -> (Vec<crate::share::Link>, Vec<String>) {
        let mut links: Vec<crate::share::Link> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        // A YouTube vertical feed is the same broadcast as the horizontal one.
        for (config, d) in self.streamed_destinations() {
            if d.is_vertical_feed() || leave_out.contains(&config) {
                continue;
            }
            let youtube = self.share_youtube.get(&config).map(String::as_str);
            match crate::share::watch_link(d.stream.service, &d.channel, youtube) {
                Ok(Some(url)) if !links.iter().any(|l| l.url == url) => {
                    links.push(crate::share::Link {
                        service: d.stream.service,
                        dest: d.name.clone(),
                        url,
                    });
                }
                Ok(_) => {}
                Err(why) if !notes.iter().any(|n| n == why) => notes.push(why.to_owned()),
                Err(_) => {}
            }
        }
        (links, notes)
    }

    /// The title and category applied to the streamed platforms: the first title set, and the
    /// first category name (YouTube keeps only a category number).
    fn share_details(&self) -> (String, String) {
        let (mut title, mut category) = (String::new(), String::new());
        for (_, d) in self.streamed_destinations() {
            let details = &d.details;
            let (t, c) = match d.stream.service {
                Service::Twitch => details
                    .twitch
                    .as_ref()
                    .map(|x| (x.title.as_str(), x.category.as_str())),
                Service::Kick => details
                    .kick
                    .as_ref()
                    .map(|x| (x.title.as_str(), x.category.as_str())),
                Service::YouTube => details.youtube.as_ref().map(|x| (x.title.as_str(), "")),
                _ => None,
            }
            .unwrap_or_default();
            if title.is_empty() {
                title = t.trim().to_owned();
            }
            if category.is_empty() {
                category = c.trim().to_owned();
            }
        }
        (title, category)
    }

    /// Streamed destinations the go-live announcement leaves out: unlisted or private YouTube
    /// broadcasts (and their vertical feeds), unless Sharing says to announce them.
    fn hidden_from_announcement(&self) -> Vec<usize> {
        if !self.settings.share.skip_hidden_youtube {
            return Vec::new();
        }
        let dests = self.streamed_destinations();
        let seen: Vec<crate::share::Announced> = dests
            .iter()
            .map(|(_, d)| crate::share::Announced {
                service: d.stream.service,
                vertical: d.is_vertical_feed(),
                privacy: d.details.youtube.as_ref().map(|y| y.privacy.as_str()),
            })
            .collect();
        dests
            .iter()
            .zip(crate::share::hidden_youtube(&seen))
            .filter_map(|((config, _), hidden)| hidden.then_some(*config))
            .collect()
    }

    /// The go-live announcement: the share message without the left-out destinations' links,
    /// or nothing when every streamed destination is left out.
    fn announcement(&self) -> Option<String> {
        let hidden = self.hidden_from_announcement();
        if !hidden.is_empty() && hidden.len() == self.streamed_destinations().len() {
            return None;
        }
        let (links, _) = self.collect_share_links(&hidden);
        let (title, category) = self.share_details();
        Some(self.fill_share_message(&links, &title, &category))
    }

    fn fill_share_message(
        &self,
        links: &[crate::share::Link],
        title: &str,
        category: &str,
    ) -> String {
        let template = match self.settings.share.template.trim() {
            "" => crate::share::DEFAULT_TEMPLATE,
            t => t,
        };
        let text = crate::share::fill(
            template,
            &crate::share::Details {
                title,
                category,
                links,
            },
        );
        if text.is_empty() {
            "I'm live!".into()
        } else {
            text
        }
    }

    /// Share (Live panel, Live deck, palette): the links and the message, while live.
    pub fn open_share(&mut self) {
        if self.stream.is_none() {
            self.toast(
                "Go live first, then Share gives you your links and a message to send".into(),
                false,
            );
            return;
        }
        let (links, notes) = self.collect_share_links(&[]);
        let (title, category) = self.share_details();
        let message = self.fill_share_message(&links, &title, &category);
        let Some(w) = self.window() else { return };
        let rows: Vec<crate::ui::ShareLinkRow> = links
            .iter()
            .map(|l| {
                let name = crate::share::platform_name(l.service);
                let same = links.iter().filter(|o| o.service == l.service).count();
                crate::ui::ShareLinkRow {
                    label: if same > 1 {
                        format!("{name} ({})", l.dest)
                    } else {
                        name.to_owned()
                    }
                    .into(),
                    url: l.url.clone().into(),
                }
            })
            .collect();
        let webhooks: Vec<SharedString> = self
            .settings
            .share
            .webhooks
            .iter()
            .filter(|h| !h.url.is_empty())
            .map(|h| h.name.clone().into())
            .collect();
        w.set_share_form(crate::ui::ShareForm {
            links: ModelRc::new(VecModel::from(rows)),
            notes: ModelRc::new(VecModel::from(
                notes
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<Vec<_>>(),
            )),
            webhooks: ModelRc::new(VecModel::from(webhooks)),
        });
        w.set_share_message(message.into());
        w.set_share_open(true);
        self.share_links = links;
        self.share_title = title;
    }

    fn copy(&mut self, text: &str, done: String) {
        match crate::shell::copy_text(text) {
            Ok(()) => self.toast(done, false),
            Err(e) => self.toast(format!("Couldn't copy: {e}"), true),
        }
    }

    pub fn share_copy_link(&mut self, i: usize) {
        if let Some(url) = self.share_links.get(i).map(|l| l.url.clone()) {
            self.copy(&url, format!("Copied {url}"));
        }
    }

    pub fn share_copy(&mut self, text: &str) {
        self.copy(text, "Message copied".into());
    }

    /// Opens a site's share page with the message (Reddit: the first link and the title).
    pub fn share_site(&mut self, site: &str, text: &str) {
        let link = self.share_links.first().map(|l| l.url.as_str());
        let Some(url) = crate::share::share_page(site, text, &self.share_title, link) else {
            return;
        };
        if let Err(e) = crate::shell::open_url(&url) {
            self.toast(format!("Couldn't open the browser: {e}"), true);
        }
    }

    /// Post to Discord in the Share window: `i` counts the webhooks that have a URL.
    pub fn share_discord(&mut self, i: usize, text: &str) {
        let hook = self
            .settings
            .share
            .webhooks
            .iter()
            .filter(|h| !h.url.is_empty())
            .nth(i)
            .cloned();
        if let Some(hook) = hook {
            self.spawn_post(&hook, text.to_owned(), false);
        }
    }

    /// Settings → Stream → Sharing → Add.
    pub fn share_add_webhook(&mut self, name: &str, url: &str) {
        if !crate::share::is_webhook_url(url) {
            self.toast(crate::share::WEBHOOK_HELP.into(), true);
            return;
        }
        let name = match name.trim() {
            "" => unique_name(
                "Discord",
                self.settings.share.webhooks.iter().map(|w| w.name.as_str()),
            ),
            n => n.to_owned(),
        };
        self.settings
            .share
            .webhooks
            .push(crate::settings::DiscordWebhook::new(&name, url));
        self.settings.save(&self.paths.settings());
        if let Some(w) = self.window() {
            w.set_share_new_name(SharedString::new());
            w.set_share_new_url(SharedString::new());
        }
        self.refresh_settings_form();
        self.toast(format!("Added {name}. Send test to check it posts."), false);
    }

    /// Posts to a webhook on a worker thread; the result comes back through `share_rx`.
    fn spawn_post(&self, hook: &crate::settings::DiscordWebhook, text: String, auto: bool) {
        let tx = self.share_tx.clone();
        let (name, url, mention) = (hook.name.clone(), hook.url.clone(), hook.mention_everyone);
        if url.is_empty() {
            let _ = tx.send(ShareResult {
                webhook: name,
                auto,
                result: Err("its URL wasn't saved; add the webhook again".into()),
            });
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("estream-discord".into())
            .spawn(move || {
                let result = crate::share::post(&url, &text, mention);
                let _ = tx.send(ShareResult {
                    webhook: name,
                    auto,
                    result,
                });
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "couldn't start the Discord post");
        }
    }

    /// Discord posts that finished.
    fn poll_share(&mut self) {
        while let Ok(r) = self.share_rx.try_recv() {
            match r.result {
                Ok(()) if r.auto => {
                    self.toast(format!("Announced on Discord ({})", r.webhook), false)
                }
                Ok(()) => self.toast(format!("Posted to Discord ({})", r.webhook), false),
                Err(e) => self.toast(
                    format!("Couldn't post to Discord ({}): {e}", r.webhook),
                    true,
                ),
            }
        }
    }

    /// Announces the stream to the Discord webhooks set to post on go-live, once it's on the
    /// air: a destination is live, and a connected YouTube's broadcast has started (or 90 s have
    /// passed, in case YouTube never says so).
    fn announce_if_live(&mut self, rows: &[LiveRow]) {
        if self.stream.is_none() {
            if self.share_live_since.take().is_some() {
                self.announcer.stream_ended();
                self.share_youtube.clear();
            }
            return;
        }
        let youtube_started = self.yt_watch.as_ref().is_none_or(|w| w.seen_live);
        let mut sending = false;
        let mut on_air = false;
        for (d, row) in self.settings.destinations.iter().zip(rows) {
            if row.state == 2 {
                sending = true;
                on_air |= d.stream.service != Service::YouTube || youtube_started;
            }
        }
        if !sending {
            return;
        }
        let since = *self.share_live_since.get_or_insert_with(Instant::now);
        if !on_air && since.elapsed() < Duration::from_secs(90) {
            return;
        }
        // Only unlisted or private YouTube is live: nothing to announce.
        let Some(text) = self.announcement() else {
            return;
        };
        let hooks: Vec<(&str, bool)> = self
            .settings
            .share
            .webhooks
            .iter()
            .map(|w| (w.url.as_str(), w.on_go_live))
            .collect();
        let due = self.announcer.due(&hooks, Instant::now());
        if due.is_empty() {
            return;
        }
        for i in due {
            if let Some(hook) = self.settings.share.webhooks.get(i) {
                self.spawn_post(hook, text.clone(), true);
            }
        }
    }

    /// Puts the Go live window's sections on screen.
    fn show_details(&mut self) {
        let (Some(w), Some(d)) = (self.window(), &self.details) else {
            return;
        };
        if !self.details_shown {
            return;
        }
        let emotes = &mut self.chat_emotes;
        let thumbnail = &mut self.thumbnail_picture;
        // Platform pictures by URL; a chosen thumbnail by its path.
        let rows = d.rows(&mut |url| match std::path::Path::new(url) {
            p if p.is_absolute() => details_thumbnail::thumbnail_picture(thumbnail, p),
            _ => emotes.picture(url),
        });
        sync_model(&self.details_model, rows);
        sync_model(&self.details_keys, d.key_rows());
        w.set_details_keys_only(d.keys_only.join(", ").into());
        w.set_details_live(d.live);
        w.set_details_saving(d.saving);
        w.set_details_setup(self.collection_name().into());
        let setup = self.collection_name();
        let (sets, set) = (self.settings.set_names(&setup), self.details_set());
        w.set_details_set_index(sets.iter().position(|n| *n == set).map_or(0, |i| i as i32));
        w.set_details_sets(ModelRc::new(VecModel::from(
            sets.into_iter().map(SharedString::from).collect::<Vec<_>>(),
        )));
        w.set_details_busy(d.busy().unwrap_or_default().into());
        w.set_details_loading(d.loading());
        w.set_details_ask(self.settings.ask_details);
        let (ids, names) = self.canvas_choices();
        w.set_details_canvas(self.streamed_canvas().map_or(-1, |c| {
            ids.iter().position(|id| *id == c).map_or(-1, |i| i as i32)
        }));
        let rows: Vec<DestCanvas> = match self.engine.as_ref() {
            Some(engine) if ids.len() > 1 => {
                let snapshot = engine.snapshot();
                self.settings
                    .destinations
                    .iter()
                    .filter(|d| d.enabled)
                    .map(|d| DestCanvas {
                        name: d.name.clone().into(),
                        canvas: Self::resolve_canvas(&snapshot, d.stream.canvas)
                            .and_then(|c| ids.iter().position(|id| *id == c))
                            .map_or(-1, |i| i as i32),
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        w.set_details_dest_canvases(ModelRc::new(VecModel::from(rows)));
        w.set_details_canvases(ModelRc::new(VecModel::from(if ids.len() > 1 {
            names
        } else {
            Vec::new()
        })));
        w.set_details_open(true);
    }

    /// The Go live window's per-destination canvas: enabled destination `row` streams canvas
    /// `index`.
    pub fn details_dest_canvas(&mut self, row: i32, index: i32) {
        let (ids, _) = self.canvas_choices();
        let Some(id) = usize::try_from(index)
            .ok()
            .and_then(|i| ids.get(i).copied())
        else {
            return;
        };
        let Some(d) = usize::try_from(row).ok().and_then(|r| {
            self.settings
                .destinations
                .iter_mut()
                .filter(|d| d.enabled)
                .nth(r)
        }) else {
            return;
        };
        d.stream.canvas = Some(id);
        self.settings.save(&self.paths.settings());
        self.show_details();
        self.refresh();
    }

    /// The canvas the enabled destinations stream, when they all stream the same one.
    fn streamed_canvas(&self) -> Option<CanvasId> {
        let snapshot = self.engine.as_ref()?.snapshot();
        let mut canvases = self
            .settings
            .enabled_destinations()
            .into_iter()
            .map(|(_, d)| Self::resolve_canvas(&snapshot, d.settings.canvas));
        let first = canvases.next()??;
        canvases.all(|c| c == Some(first)).then_some(first)
    }

    /// The Go live window's Canvas choice: every destination streams canvas `index`.
    pub fn details_canvas(&mut self, index: i32) {
        let (ids, _) = self.canvas_choices();
        let Some(id) = usize::try_from(index).ok().and_then(|i| ids.get(i)) else {
            return;
        };
        for d in &mut self.settings.destinations {
            d.stream.canvas = Some(*id);
        }
        self.settings.save(&self.paths.settings());
        self.show_details();
        self.refresh();
    }

    /// Takes in the Go live window's background results.
    fn tick_details(&mut self) {
        self.tick_details_thumbnail();
        let Some(d) = &mut self.details else { return };
        let outcome = d.poll();
        // Category pictures that arrived: show them.
        if self.details_shown && self.chat_emotes.poll() {
            self.show_details();
        }
        match outcome {
            None => {}
            Some(crate::golive::Outcome::Changed) => self.show_details(),
            Some(crate::golive::Outcome::Done(applied)) => self.details_done(applied),
        }
    }

    /// Every platform is set up: remember the details, switch keys where the chosen broadcast
    /// needs it, and start the video (or, while live, just say it's saved).
    fn details_done(&mut self, applied: Vec<(usize, crate::golive::Applied)>) {
        let Some(window) = self.details.take() else {
            return;
        };
        if let Some(w) = self.window() {
            w.set_details_open(false);
            w.set_details_set_naming("".into());
            w.set_details_set_error("".into());
        }
        // The window's set keeps them too, for the setup's next Go live, and is its choice.
        let set = self.details_set();
        let (mut lines, link) = self.remember_applied(applied, &set);
        if !window.errors.is_empty() {
            // Without the window: going live anyway, with what went wrong.
            lines.extend(window.errors.iter().cloned());
        }
        if window.live {
            self.toast(format!("Saved\n{}", lines.join("\n")), false);
            return;
        }
        // Opened by the live panel: start just those destinations (except the skipped ones).
        let only = std::mem::take(&mut self.details_only);
        if !only.is_empty() {
            let skipped = window.skipped();
            let start: Vec<usize> = only.into_iter().filter(|c| !skipped.contains(c)).collect();
            if !start.is_empty() {
                self.start_destinations(&start, lines);
            }
            if !window.errors.is_empty() {
                self.toast(window.errors.join("\n"), true);
            }
            return;
        }
        self.start_stream(&window.skipped(), lines);
        if !window.errors.is_empty() {
            self.toast(window.errors.join("\n"), true);
        } else if let Some(url) = link
            && let Some(text) = self.window().map(|w| w.get_toast_text().to_string())
        {
            self.toast_with_action(text, false, "Open on YouTube", ToastAction::OpenUrl(url));
        }
    }

    /// Keeps what was applied on each platform (by settings index) as that destination's last
    /// details and in the open setup's set `set` (which becomes its choice). Returns a line per
    /// platform and the YouTube watch link, if any.
    fn remember_applied(
        &mut self,
        applied: Vec<(usize, crate::golive::Applied)>,
        set: &str,
    ) -> (Vec<String>, Option<String>) {
        let mut lines = Vec::new();
        let mut link = None;
        let setup = self.collection_name();
        self.settings.choose_set(&setup, set);
        for (config, a) in applied {
            if let Some(d) = self.settings.destinations.get_mut(config) {
                d.details = a.details.clone().or(&d.details);
                d.keep_setup_details(&setup, set, a.details);
                if let Some(setup) = a.switch {
                    d.stream.server = setup.server;
                    d.set_key(&setup.key);
                }
            }
            if let Some(id) = a.created {
                self.yt_created = Some((id, Instant::now()));
            }
            if let Some(url) = &a.link {
                self.share_youtube.insert(config, url.clone());
            }
            link = link.or(a.link);
            lines.push(a.message);
        }
        self.settings.save(&self.paths.settings());
        (lines, link)
    }

    pub fn details_text(&mut self, row: i32, field: &str, value: &str) {
        if let Some(d) = &mut self.details
            && let Some(i) = d.section_of_row(row)
        {
            d.text(i, field, value);
        }
    }

    pub fn details_flag(&mut self, row: i32, field: &str, value: bool) {
        if let Some(d) = &mut self.details
            && let Some(i) = d.section_of_row(row)
        {
            d.flag(i, field, value);
        }
        self.show_details();
    }

    pub fn details_choose(&mut self, row: i32, field: &str, index: i32) {
        if let Some(d) = &mut self.details
            && let Some(i) = d.section_of_row(row)
        {
            d.choose(i, field, index);
        }
        self.show_details();
    }

    pub fn details_retry(&mut self, row: i32) {
        if let Some(d) = &mut self.details
            && let Some(i) = d.section_of_row(row)
        {
            d.retry(i);
        }
        self.show_details();
    }

    /// "Get stream key and try again": the destination's key from its account (in the
    /// background), then the section tries again ([`Self::apply_stream_fill`]).
    pub fn details_get_key(&mut self, row: i32) {
        let Some((i, config)) = self.details.as_ref().and_then(|d| {
            let i = d.section_of_row(row)?;
            Some((i, d.config_of(i)?))
        }) else {
            return;
        };
        self.details_key_wait = Some((config, i));
        self.fill_from_account(config);
        self.toast("Getting your stream key…".into(), false);
    }

    /// "Go live without <platform>".
    pub fn details_skip(&mut self, row: i32) {
        if let Some(d) = &mut self.details
            && let Some(i) = d.section_of_row(row)
        {
            d.skip(i);
            if d.busy().is_none() {
                d.apply();
            }
        }
        self.show_details();
    }

    /// Opens YouTube Studio where a section's vertical canvas is set.
    pub fn details_studio(&mut self, row: i32) {
        let url = self
            .details
            .as_ref()
            .and_then(|d| d.studio_link(d.section_of_row(row)?));
        if let Some(url) = url
            && let Err(e) = crate::shell::open_url(&url)
        {
            self.toast(format!("Couldn't open YouTube Studio ({e})"), true);
        }
    }

    pub fn details_set_ask(&mut self, ask: bool) {
        self.settings.ask_details = ask;
        self.settings.save(&self.paths.settings());
    }

    /// Go Live (or Save) in the window.
    pub fn details_go(&mut self) {
        let Some(d) = &mut self.details else { return };
        if d.busy().is_some() {
            return;
        }
        if d.check_keys(true) {
            let keys = d.keys.clone();
            if d.apply() {
                self.keep_keys(&keys);
            } else {
                self.toast("Still loading your stream details…".into(), false);
            }
        }
        self.show_details();
    }

    /// Text typed in the Go live window's key entry `i` (a platform whose key changes).
    pub fn details_key_text(&mut self, i: i32, field: &str, value: &str) {
        if let (Some(d), Ok(i)) = (&mut self.details, usize::try_from(i)) {
            d.key_text(i, field, value);
        }
    }

    /// Opens the page with the server and key of key entry `i`.
    pub fn details_key_page(&mut self, i: i32) {
        let url = self
            .details
            .as_ref()
            .zip(usize::try_from(i).ok())
            .and_then(|(d, i)| d.keys.get(i)?.service.key_page());
        if let Some(Err(e)) = url.map(crate::shell::open_url) {
            self.toast(format!("Couldn't open your browser: {e}"), true);
        }
    }

    /// Saves the servers and keys typed in the Go live window (an empty one keeps what was
    /// saved).
    fn keep_keys(&mut self, keys: &[crate::golive::KeyEntry]) {
        for k in keys {
            let Some(d) = self.settings.destinations.get_mut(k.config) else {
                continue;
            };
            if !k.server.is_empty() {
                d.stream.server = k.server.clone();
            }
            if !k.key.is_empty() {
                d.set_key(&k.key);
            }
        }
        if !keys.is_empty() {
            self.settings.save(&self.paths.settings());
        }
    }

    /// Save in the window before going live: keeps the details in the open setup and closes,
    /// without sending anything to the platforms.
    pub fn details_save(&mut self) {
        let Some(d) = &mut self.details else { return };
        if d.busy().is_some() || d.live {
            return;
        }
        if !d.check_keys(false) {
            self.show_details();
            return;
        }
        let saved = d.to_save();
        let (keys, only_keys) = (d.keys.clone(), d.sections.is_empty());
        self.keep_keys(&keys);
        if only_keys {
            self.details_closed();
            self.toast("Server and stream key saved".into(), false);
            return;
        }
        if saved.is_empty() {
            self.toast("Still loading your stream details…".into(), false);
            return;
        }
        let setup = self.collection_name();
        let set = self.details_set();
        self.settings.choose_set(&setup, &set);
        for (config, details) in saved {
            if let Some(dest) = self.settings.destinations.get_mut(config) {
                dest.keep_setup_details(&setup, &set, details);
            }
        }
        self.settings.save(&self.paths.settings());
        self.details_closed();
        self.toast(format!("Stream details “{set}” saved for “{setup}”"), false);
    }

    /// The set of details the Go live window works with: the one picked in it, else the open
    /// setup's chosen one.
    fn details_set(&self) -> String {
        let setup = self.collection_name();
        let names = self.settings.set_names(&setup);
        if names.contains(&self.details_set_name) {
            self.details_set_name.clone()
        } else {
            self.settings.chosen_set(&setup)
        }
    }

    /// A set was picked in the window's Details dropdown: every section fills in from it.
    pub fn details_set_picked(&mut self, index: i32) {
        let setup = self.collection_name();
        let Some(name) = usize::try_from(index)
            .ok()
            .and_then(|i| self.settings.set_names(&setup).get(i).cloned())
        else {
            return;
        };
        self.details_set_name = name.clone();
        let dests = &self.settings.destinations;
        if let Some(d) = &mut self.details {
            d.fill_from(|config| {
                dests
                    .get(config)
                    .map(|dest| dest.own_details(&setup, &name))
                    .unwrap_or_default()
            });
        }
        self.show_details();
    }

    /// Save as new: the window's details become a new set of the open setup, chosen.
    pub fn details_set_new(&mut self, name: &str) {
        let Some(d) = &self.details else { return };
        let saved = d.to_save();
        if saved.is_empty() {
            self.toast("Still loading your stream details…".into(), false);
            return;
        }
        let setup = self.collection_name();
        let name = match self.settings.add_set(&setup, name) {
            Ok(name) => name,
            Err(e) => return self.details_set_error(e),
        };
        for (config, details) in saved {
            if let Some(dest) = self.settings.destinations.get_mut(config) {
                dest.keep_setup_details(&setup, &name, details);
            }
        }
        self.details_set_name = name.clone();
        self.settings.save(&self.paths.settings());
        self.details_set_error(String::new());
        self.toast(
            format!("Stream details “{name}” saved for “{setup}”"),
            false,
        );
    }

    /// Renames the window's set.
    pub fn details_set_rename(&mut self, name: &str) {
        let setup = self.collection_name();
        let old = self.details_set();
        match self.settings.rename_set(&setup, &old, name) {
            Ok(new) => {
                self.details_set_name = new;
                self.settings.save(&self.paths.settings());
                self.details_set_error(String::new());
            }
            Err(e) => self.details_set_error(e),
        }
    }

    /// Deletes the window's set; the window fills in from the one chosen instead.
    pub fn details_set_delete(&mut self) {
        let setup = self.collection_name();
        let old = self.details_set();
        if let Err(e) = self.settings.delete_set(&setup, &old) {
            self.toast(e, true);
            return;
        }
        self.settings.save(&self.paths.settings());
        let chosen = self.settings.chosen_set(&setup);
        let index = self
            .settings
            .set_names(&setup)
            .iter()
            .position(|n| *n == chosen);
        self.details_set_picked(index.map_or(0, |i| i as i32));
        self.toast(format!("Stream details “{old}” deleted"), false);
    }

    /// Shows a problem with a set's name in the window ("" none); the name field closes when
    /// there is none.
    fn details_set_error(&mut self, error: String) {
        self.show_details();
        if let Some(w) = self.window() {
            if error.is_empty() {
                w.set_details_set_naming("".into());
            }
            w.set_details_set_error(error.into());
        }
    }

    /// The window was closed (Cancel, Escape). While details are being applied it stays open,
    /// so a broadcast isn't made with nobody going live on it.
    pub fn details_closed(&mut self) {
        if self.details.as_ref().is_some_and(|d| d.busy().is_some()) {
            return;
        }
        self.details = None;
        self.details_only.clear();
        if let Some(w) = self.window() {
            // Closed after the Cancel click has finished: removing the window during its own
            // click left the pointer stuck on it, and the next clicks (the destinations panel's
            // Start) went nowhere until the mouse moved away.
            let w = w.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(w) = w.upgrade() {
                    w.set_details_open(false);
                    w.set_details_set_naming("".into());
                    w.set_details_set_error("".into());
                }
            });
        }
    }

    /// Start or stop one destination (by settings index) from the live panel. Starting one whose
    /// platform account is connected sets up its details first, as Go Live does.
    pub fn live_toggle(&mut self, config: usize) {
        if config >= self.settings.destinations.len() {
            return;
        }
        let live = self.stream_dests.iter().position(|d| d.config == config);
        let active = match (&self.stream, live) {
            (Some(stream), Some(k)) => stream.destinations()[k].is_active(),
            _ => false,
        };
        if active {
            // Start and Stop share the button: a second click right after Start is a
            // double-click, not a request to end the stream.
            if live.is_some_and(|k| self.stream_dests[k].started.elapsed() < STOP_GRACE) {
                return;
            }
            // Stopping the last running destination ends the stream for viewers: confirm it.
            let others = self.stream.as_ref().is_some_and(|s| {
                s.destinations()
                    .iter()
                    .enumerate()
                    .any(|(k, d)| Some(k) != live && d.is_active())
            });
            if !others
                && !self
                    .end_arm
                    .press(crate::confirm::Origin::Button, Instant::now())
            {
                self.toast("Click Stop again to end the stream".into(), false);
                return;
            }
            self.stop_destination(config);
            return;
        }
        if self.details.is_some() {
            self.show_details();
            return;
        }
        self.open_live_start(vec![config]);
    }

    /// The live panel's footer button. Offline it is Go Live (every ticked destination). While
    /// live it starts the ticked destinations that are off, together, next to the live ones.
    pub fn live_start_selected(&mut self) {
        if self.stream.is_none() {
            self.start_checked(
                PendingStart::GoLive {
                    ask: self.settings.ask_details,
                },
                crate::confirm::Origin::Button,
            );
            return;
        }
        if self.details.is_some() {
            self.show_details();
            return;
        }
        let targets = self.selected_offline();
        if targets.is_empty() {
            return;
        }
        self.open_live_start(targets);
    }

    /// Ticked (enabled) destinations that aren't streaming right now, by settings index.
    fn selected_offline(&self) -> Vec<usize> {
        let active: Vec<usize> = match &self.stream {
            Some(stream) => self
                .stream_dests
                .iter()
                .zip(stream.destinations())
                .filter(|(_, d)| d.is_active())
                .map(|(t, _)| t.config)
                .collect(),
            None => Vec::new(),
        };
        self.settings
            .destinations
            .iter()
            .enumerate()
            .filter(|(i, d)| d.enabled && !active.contains(i))
            .map(|(i, _)| i)
            .collect()
    }

    /// Sets up the details of `configs` (settings indices), as Go Live does, then starts just
    /// those destinations.
    fn open_live_start(&mut self, configs: Vec<usize>) {
        self.live_start(configs, self.settings.ask_details);
    }

    /// As [`Self::open_live_start`], showing the window only when `ask`.
    fn live_start(&mut self, configs: Vec<usize>, ask: bool) {
        let dests: Vec<(usize, &crate::settings::DestinationConfig)> = configs
            .iter()
            .filter_map(|&c| Some((c, self.settings.destinations.get(c)?)))
            .collect();
        if dests.is_empty() {
            return;
        }
        let setup = self.collection_name();
        let set = self.settings.chosen_set(&setup);
        self.details_set_name.clear();
        let portrait = self.portrait_dests(&dests);
        let mut window = if ask {
            crate::golive::Window::open(&dests, self.golive_sessions(), &setup, &set)
        } else {
            crate::golive::Window::remembered(&dests, self.golive_sessions(), &setup, &set)
        };
        window.set_portrait(portrait);
        if !window.has_sections() {
            self.start_destinations(&configs, Vec::new());
            return;
        }
        self.details_shown = ask;
        self.details_only = configs;
        self.details = Some(window);
        if self.details_shown {
            self.show_details();
        } else {
            self.toast("Setting up your stream details…".into(), false);
        }
    }

    /// Starts one destination (by settings index), next to any already live.
    fn start_destination(&mut self, config: usize, lines: Vec<String>) {
        self.start_destinations(&[config], lines);
    }

    /// Starts `configs` (settings indices) together, next to any already live; `lines` says
    /// what was set up on their platforms.
    fn start_destinations(&mut self, configs: &[usize], lines: Vec<String>) {
        // A running upload test would take the stream's upload: stop it.
        self.upload_test = None;
        let Some(engine) = &self.engine else { return };
        let picked: Vec<(usize, estream_media::Destination)> = configs
            .iter()
            .filter_map(|&c| Some((c, self.settings.destinations.get(c)?.to_destination())))
            .collect();
        if picked.is_empty() {
            return;
        }
        match &mut self.stream {
            None => {
                let dests: Vec<_> = picked.iter().map(|(_, d)| d.clone()).collect();
                match estream_media::MultiStream::start(engine, &dests) {
                    Ok(stream) => {
                        self.stream = Some(stream);
                        self.stream_dests = picked.iter().map(|(c, _)| LiveDest::new(*c)).collect();
                    }
                    Err(e) => {
                        let wanted: Vec<_> = dests.iter().map(|d| d.settings.canvas).collect();
                        let hint = self.tall_canvas_hint(&e, &wanted);
                        self.toast(format!("Couldn't go live: {e}{hint}"), true);
                        return;
                    }
                }
            }
            Some(stream) => {
                for (config, dest) in &picked {
                    match self.stream_dests.iter().position(|d| d.config == *config) {
                        Some(k) => {
                            stream.restart_destination(engine, k, dest);
                            self.stream_dests[k] = LiveDest::new(*config);
                        }
                        None => {
                            stream.add_destination(engine, dest);
                            self.stream_dests.push(LiveDest::new(*config));
                        }
                    }
                }
            }
        }
        let names: Vec<&str> = picked.iter().map(|(_, d)| d.name.as_str()).collect();
        let mut text = format!("Going live on {}", names.join(", "));
        for line in lines {
            text.push('\n');
            text.push_str(&line);
        }
        self.toast(text, false);
        self.update_outputs();
    }

    fn stop_destination(&mut self, config: usize) {
        let Some(engine) = &self.engine else { return };
        let (Some(stream), Some(k)) = (
            &mut self.stream,
            self.stream_dests.iter().position(|d| d.config == config),
        ) else {
            return;
        };
        stream.stop_destination(engine, k);
        let d = &self.settings.destinations[config];
        let rumble = d.stream.service == Service::Rumble;
        if d.stream.service == Service::YouTube && !d.is_vertical_feed() {
            self.drop_unused_broadcast();
        }
        if rumble && self.rumble_sending.take().is_some() {
            self.rumble_ended();
        } else {
            let name = self.settings.destinations[config].name.clone();
            self.toast(format!("Ended the stream on {name}"), false);
        }
        self.update_outputs();
    }

    fn toggle_recording(&mut self) {
        let Some(engine) = &self.engine else { return };
        if let Some(rec) = self.recording.take() {
            self.record_arm.clear();
            match rec.stop_all(engine) {
                Ok(paths) => {
                    let message = match paths.as_slice() {
                        [one] => format!("Saved {}", one.display()),
                        many => format!(
                            "Saved {} files in {}",
                            many.len(),
                            many.first()
                                .and_then(|p| p.parent())
                                .map_or(String::new(), |d| d.display().to_string())
                        ),
                    };
                    self.toast(message, false);
                    // The markers follow the recording if it was remuxed to MP4.
                    if let (Some((original, started, _)), Some(last)) =
                        (self.markers.take(), paths.first())
                    {
                        if let Err(e) = estream_clips::markers::Markers::rename(&original, last) {
                            tracing::warn!(error = %e, "couldn't move the recording markers");
                        }
                        self.finished_recordings
                            .push((last.clone(), started, Instant::now()));
                        if self.finished_recordings.len() > 8 {
                            self.finished_recordings.remove(0);
                        }
                    }
                    self.last_recording = paths.first().cloned();
                    self.last_output = paths.into_iter().next();
                    self.refresh_recordings();
                }
                Err(e) => {
                    self.markers = None;
                    self.toast(format!("Recording failed: {e}"), true);
                }
            }
        } else {
            // Recordings are named after the open setup.
            self.settings.recording.setup = self.collection_name();
            let (along, mut left_out) = self.sources_to_take_along();
            let settings = &self.settings.recording;
            let only_sources = settings.sources_only;
            if only_sources && along.is_empty() {
                let why = self.no_source_to_record();
                self.toast(why, true);
                return;
            }
            match estream_media::Recording::start_with(engine, settings, &along) {
                Ok(mut rec) => {
                    left_out.append(&mut rec.left_out);
                    self.markers = Some((
                        rec.path.clone(),
                        Instant::now(),
                        estream_clips::markers::Markers::default(),
                    ));
                    let sources = rec.sources.len();
                    self.recording = Some(rec);
                    let missing: Vec<String> = left_out
                        .iter()
                        .map(|(name, why)| format!("not “{name}”: {why}"))
                        .collect();
                    let started = match (only_sources, sources) {
                        (true, 1) => "Recording 1 source, without the canvas".into(),
                        (true, n) => format!("Recording {n} sources, without the canvas"),
                        (false, 0) => "Recording started".into(),
                        (false, 1) => "Recording started with 1 source in its own file".into(),
                        (false, n) => {
                            format!("Recording started with {n} sources in their own files")
                        }
                    };
                    if missing.is_empty() {
                        self.toast(started, false);
                    } else {
                        let missing = missing.join(", ");
                        self.toast(format!("{started}, but {missing}"), true);
                    }
                }
                Err(e) if only_sources => {
                    let why = source_rec_ui::plain(&e);
                    self.toast(format!("Couldn't start recording: {why}"), true)
                }
                Err(e) => {
                    let hint = self.recording_canvas_hint(&e);
                    self.toast(format!("Couldn't start recording: {e}{hint}"), true)
                }
            }
        }
        self.update_outputs();
        // The marks in the source list.
        self.refresh();
    }

    fn toggle_replay(&mut self) {
        let Some(engine) = &self.engine else { return };
        if let Some(replay) = self.replay.take() {
            let _ = replay.stop(engine);
            self.toast("Replay buffer stopped".into(), false);
        } else {
            self.settings.recording.setup = self.collection_name();
            match estream_media::ReplayBuffer::start(engine, &self.settings.recording) {
                Ok(r) => {
                    self.replay = Some(r);
                    let secs = self.settings.recording.replay_seconds;
                    self.toast(
                        format!(
                            "Replay buffer on — keeps the last {secs} s (Ctrl+Shift+R to save)"
                        ),
                        false,
                    );
                }
                Err(e) => {
                    let hint = self.recording_canvas_hint(&e);
                    self.toast(format!("Couldn't start the replay buffer: {e}{hint}"), true)
                }
            }
        }
        self.update_outputs();
    }

    /// Saves a clip of the clip hotkey's length into the clip library (Ctrl+Shift+R, the
    /// palette, the remote API and macros all land here). It finishes in the background.
    fn save_replay(&mut self) {
        let secs = self.settings.clips.hotkey_seconds.clamp(5, 600) as u64;
        if let Err(e) = self.request_clip(Duration::from_secs(secs), Duration::ZERO) {
            self.toast(e, false);
        }
    }

    /// Asks the clipper for a manual clip around now.
    fn request_clip(&mut self, before: Duration, after: Duration) -> Result<(), String> {
        self.clipper.request(
            estream_clips::EventKind::Manual,
            None,
            Instant::now(),
            before,
            after,
            self.replay.is_some(),
        )
    }

    // ------------------------------------------------------------ clips

    fn tick_clips(&mut self) {
        let notices = self.clipper.tick(crate::clips::Ctx {
            studio: self.engine.as_ref(),
            studio_replay: self.replay.as_ref(),
            settings: &self.settings.clips,
            recording: &self.settings.recording,
            gpu: &self.gpu,
        });
        for notice in notices {
            self.on_clip_notice(notice);
        }
        // The listener took another port (the usual one was busy): the games' config files
        // still name the old one, so they need connecting again.
        if let Some(port) = self.clipper.gsi_port()
            && port != self.settings.clips.gsi_port
        {
            self.settings.clips.gsi_port = port;
            self.settings.save(&self.paths.settings());
            self.toast(
                format!("Game integrations moved to port {port}: press Connect again in Settings → Clips"),
                true,
            );
        }
    }

    fn on_clip_notice(&mut self, notice: crate::clips::Notice) {
        use crate::clips::Notice;
        match notice {
            Notice::Saved { path, title } => {
                if self.settings.clips.sound {
                    crate::clips::play_saved_sound();
                }
                self.toast(format!("Clip saved: {title}"), false);
                // Remote tools hear about it as a saved replay (ReplayBufferSaved).
                self.last_replay = Some(path.clone());
                self.last_output = Some(path);
                if self.window().is_some_and(|w| w.get_clips_open()) {
                    self.refresh_clips();
                }
            }
            Notice::Failed(e) => self.toast(e, true),
            Notice::GameStarted(game) => {
                if self.settings.clips.mode {
                    self.toast(format!("Clip mode: {game}"), false);
                }
                self.update_outputs();
            }
            Notice::GameStopped(game) => {
                if self.settings.clips.mode {
                    self.toast(format!("{game} closed"), false);
                }
                self.update_outputs();
            }
            Notice::AskIsGame { exe, title } => {
                self.toast(
                    format!("Is {exe} a game? Answer in Settings → Clips to clip it."),
                    false,
                );
                self.clip_ask = Some((exe, title));
            }
            Notice::Thumbnail => {
                if self.window().is_some_and(|w| w.get_clips_open()) {
                    self.refresh_clips();
                }
            }
            Notice::HotkeyConflict(key) => self.toast(
                format!(
                    "{} (Settings → Clips)",
                    estream_automation::hotkeys::unavailable_message(&key)
                ),
                true,
            ),
            Notice::Event { game, kind, at } => {
                // Hype outside a known game still fires "any game" triggers.
                if let Some(t) = crate::clips::trigger_kind(&kind)
                    && let Some(mut runner) = self.runner.take()
                {
                    runner.game_event(game.as_deref().unwrap_or(""), t, at);
                    self.runner = Some(runner);
                }
                // Into the recording that was running at `at`: the current one, or (for events
                // read from replay files after the match) one that has finished since.
                if let Some((path, started, markers)) = &mut self.markers
                    && at >= *started
                {
                    markers.push(estream_clips::markers::Marker {
                        kind,
                        game,
                        at: at.duration_since(*started).as_secs_f64(),
                    });
                    if let Err(e) = markers.save(path) {
                        tracing::warn!(error = %e, "couldn't save the recording markers");
                    }
                } else if let Some((path, started, _)) = self
                    .finished_recordings
                    .iter()
                    .rev()
                    .find(|(_, started, stopped)| at >= *started && at <= *stopped)
                {
                    let path = path.clone();
                    let at = at.duration_since(*started).as_secs_f64();
                    let mut markers =
                        estream_clips::markers::Markers::load(&path).unwrap_or_default();
                    markers.push(estream_clips::markers::Marker {
                        kind: kind.clone(),
                        game,
                        at,
                    });
                    if let Err(e) = markers.save(&path) {
                        tracing::warn!(error = %e, "couldn't save the recording markers");
                    }
                    // Its details were read when it finished: add the late event to them, so
                    // the Clips view shows it (a recording not read yet picks it up then).
                    if self
                        .recordings
                        .get(&path)
                        .is_some_and(|c| c.meta.duration > 0.0)
                    {
                        let changed = self.recordings.update(&path, |meta| {
                            let i = meta.events.partition_point(|m| m.at <= at);
                            meta.events.insert(i, estream_clips::ClipMark { kind, at });
                        });
                        if let Err(e) = changed {
                            tracing::warn!(error = %e, "couldn't update a recording's events");
                        } else if self.showing_recordings() {
                            self.refresh_clips();
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ montages

    /// Opens Montages (`wizard`: straight into a new montage).
    fn open_montages(&mut self, wizard: bool) {
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        if wizard {
            self.montage_ui.new_with_clips(&ctx, Vec::new());
        } else {
            self.montage_ui.open(&ctx);
        }
        self.refresh_montages();
        if let Some(w) = self.window() {
            w.set_clips_open(false);
            w.set_automation_open(false);
            w.set_montage_open(true);
        }
    }

    fn refresh_montages(&mut self) {
        let Some(w) = self.window() else { return };
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        w.set_montage_form(self.montage_ui.form(&ctx));
    }

    fn tick_montages(&mut self) {
        let open = self.window().is_some_and(|w| w.get_montage_open());
        // While clips are picked, files that came or went on disk show up like in Clips.
        if open
            && self.montage_ui.picking()
            && self.clips_ui.refreshed_at.elapsed() >= Duration::from_secs(30)
        {
            self.clips_ui.refreshed_at = Instant::now();
            self.clipper.library.refresh();
        }
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        let (changed, effects) = self.montage_ui.tick(&ctx);
        self.montage_effects(effects);
        if open && changed {
            self.refresh_montages();
        }
    }

    fn montage_effects(&mut self, effects: Vec<crate::montage::Effect>) {
        use crate::montage::Effect;
        for effect in effects {
            match effect {
                Effect::Toast(text, error) => self.toast(text, error),
                Effect::AddClip {
                    path,
                    title,
                    duration,
                } => {
                    let meta = crate::montage::clip_meta(&title, duration);
                    match self.clipper.library.add(&path, meta) {
                        Ok(_) => self.clipper.make_thumbnail(path.clone(), duration / 2.0),
                        Err(e) => {
                            self.toast(format!("Couldn't add the montage to clips: {e}"), true)
                        }
                    }
                    self.last_output = Some(path);
                }
                Effect::SetBookend { outro, path } => {
                    if outro {
                        self.settings.clips.montage_outro = path;
                    } else {
                        self.settings.clips.montage_intro = path;
                    }
                    self.settings.save(&self.paths.settings());
                }
            }
        }
    }

    pub fn montage_action(&mut self, field: &str, index: i32, value: f32) {
        if field == "close" {
            self.montage_ui.close();
            return;
        }
        let picking = self.montage_ui.picking();
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        let effects = self.montage_ui.action(&ctx, field, index, value);
        self.montage_effects(effects);
        self.refresh_picked_library(picking);
        self.refresh_montages();
    }

    pub fn montage_text(&mut self, field: &str, text: &str) {
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        let effects = self.montage_ui.text(&ctx, field, text);
        self.montage_effects(effects);
        self.refresh_montages();
    }

    /// Looks for clips that came or went on disk when picking them has just started.
    fn refresh_picked_library(&mut self, was_picking: bool) {
        if !was_picking && self.montage_ui.picking() {
            self.clipper.library.refresh();
        }
    }

    pub fn montage_key(&mut self, text: &str, ctrl: bool, shift: bool) {
        let picking = self.montage_ui.picking();
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        let effects = self.montage_ui.key(&ctx, text, ctrl, shift);
        self.montage_effects(effects);
        self.refresh_picked_library(picking);
        self.refresh_montages();
    }

    /// Whether the Clips view lists recordings rather than clips.
    fn showing_recordings(&self) -> bool {
        self.clips_ui.recordings
    }

    /// The game a clip's folder names ("Clips/Apex Legends/…"), if it sits in one.
    fn game_folder_of(&self, path: &std::path::Path) -> Option<String> {
        let parent = path.parent()?;
        if parent == self.clipper.library.root() {
            return None;
        }
        let name = parent.file_name()?.to_string_lossy().into_owned();
        (name != "Other").then_some(name)
    }

    /// Moves clips or recordings of the shown library to the trash, with their sidecars,
    /// thumbnails and (for recordings) marker files, and deletes their scrub frames. Returns
    /// whether the trash has them, and what couldn't be deleted.
    fn delete_entries(&mut self, paths: &[PathBuf]) -> (bool, Vec<String>) {
        use estream_clips::library::{sidecar_path, thumbnail_path};
        // Found before the files go: the folder name comes from a file's size and date.
        let cache = self.paths.clip_previews();
        let frames: Vec<_> = paths
            .iter()
            .map(|p| crate::clips::scrub_dir(&cache, p))
            .collect();
        let present: Vec<&PathBuf> = paths.iter().filter(|p| p.exists()).collect();
        let mut failed = Vec::new();
        let mut kept = match crate::shell::trash_all(&present) {
            Ok(kept) => kept,
            // One that can't go (open in another program) may have stopped the rest.
            Err(_) => {
                let mut kept = true;
                for p in present.into_iter().filter(|p| p.exists()) {
                    match crate::shell::trash(p) {
                        Ok(k) => kept &= k,
                        Err(e) => failed.push(format!(
                            "{}: {e}",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        )),
                    }
                }
                kept
            }
        };
        let recordings = self.showing_recordings();
        let mut companions = Vec::new();
        for (path, frames) in paths.iter().zip(frames) {
            if path.exists() {
                continue;
            }
            companions.extend([sidecar_path(path), thumbnail_path(path)]);
            if recordings {
                companions.push(estream_clips::markers::markers_path(path));
            }
            if let Some(dir) = frames {
                let _ = std::fs::remove_dir_all(dir);
            }
            if self.clips_ui.scrub.as_ref().is_some_and(|(p, _)| p == path) {
                self.clips_ui.scrub = None;
            }
            self.shown_library_mut().forget(path);
        }
        companions.retain(|p| p.exists());
        match crate::shell::trash_all(&companions) {
            Ok(k) => kept &= k,
            Err(e) => tracing::warn!(error = %e, "couldn't delete a clip's details"),
        }
        (kept, failed)
    }

    /// Saves the title being typed to the clip it was typed for, even if another one is
    /// selected by now.
    fn save_clip_title(&mut self) {
        if self.store_clip_title() {
            self.refresh_clips();
        }
    }

    /// Writes the title being typed to its entry, without showing it yet. Returns whether there
    /// was an entry to write it to.
    fn store_clip_title(&mut self) -> bool {
        let Some((path, text)) = self.clips_ui.title_draft.take() else {
            return false;
        };
        let title = text.trim().to_owned();
        let library = if self.recordings.get(&path).is_some() {
            &mut self.recordings
        } else if self.clipper.library.get(&path).is_some() {
            &mut self.clipper.library
        } else {
            return false; // deleted meanwhile
        };
        if let Err(e) = library.update(&path, |m| {
            m.title = (!title.is_empty()).then_some(title);
        }) {
            self.toast(format!("Couldn't rename it: {e}"), true);
        }
        true
    }

    /// Opens the Montage wizard with `clips` already picked.
    fn open_montage_with(&mut self, clips: Vec<PathBuf>) {
        let ctx = montage_ctx(
            &self.gpu,
            &self.settings,
            &self.clipper.library,
            self.files_being_written(),
        );
        self.montage_ui.new_with_clips(&ctx, clips);
        self.refresh_montages();
        if let Some(w) = self.window() {
            w.set_clips_open(false);
            w.set_automation_open(false);
            w.set_montage_open(true);
        }
    }

    // ------------------------------------------------------------ shorts

    /// Opens Make a short for the clip or recording at `path`, from its trim range. The first
    /// template is made from the montage intro and outro when there are none yet.
    fn open_short(&mut self, path: PathBuf) {
        let Some(entry) = self.shown_library().get(&path).cloned() else {
            return;
        };
        let meta = &entry.meta;
        let mut duration = meta.duration;
        if duration <= 0.0 {
            duration = estream_media::probe_duration(&path).unwrap_or(0.0);
        }
        if duration <= 0.0 {
            self.toast("Couldn't read this file's length".into(), true);
            return;
        }
        let selected = self.clips_ui.selected.as_ref() == Some(&path);
        let (start, end) = if selected && self.clips_ui.trim_out > self.clips_ui.trim_in + 0.05 {
            (self.clips_ui.trim_in, self.clips_ui.trim_out)
        } else {
            (0.0, duration)
        };
        let game = meta.game.clone().or_else(|| self.game_folder_of(&path));
        // The user's title, else the strongest moment, else the game (file names of
        // recordings read badly as a title).
        let title = meta
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| (!meta.events.is_empty()).then(|| meta.display_title()))
            .or_else(|| game.clone())
            .unwrap_or_else(|| "Clip".into());
        let source = crate::shorts::Source {
            game,
            created: meta.created.with_timezone(&chrono::Local),
            events: meta.events.iter().map(|e| e.at).collect(),
            path,
            title,
            duration,
            start,
            end,
        };
        let clips = &mut self.settings.clips;
        if clips.short_templates.is_empty() {
            let first = estream_montage::short::ShortTemplate::first(
                clips.montage_intro.clone(),
                clips.montage_outro.clone(),
            );
            clips.short_default = first.id;
            clips.short_templates.push(first);
            self.settings.save(&self.paths.settings());
        }
        self.clips_ui.stop_playback();
        let templates = self.settings.clips.short_templates.clone();
        let default = self.settings.clips.short_default;
        let variables = self
            .engine
            .as_ref()
            .map(|e| e.snapshot().variables.clone())
            .unwrap_or_default();
        let ctx = crate::shorts::Ctx {
            gpu: &self.gpu,
            montages: self.settings.recording.folder.join("Montages"),
            youtube: &self.youtube,
        };
        self.short_ui
            .open(&ctx, source, templates, default, variables);
        if let Some(w) = self.window() {
            w.set_short_open(true);
        }
        self.refresh_clips();
        self.refresh_short();
    }

    fn refresh_short(&mut self) {
        let Some(w) = self.window() else { return };
        let ctx = crate::shorts::Ctx {
            gpu: &self.gpu,
            montages: self.settings.recording.folder.join("Montages"),
            youtube: &self.youtube,
        };
        w.set_short_form(self.short_ui.form(&ctx));
    }

    fn tick_shorts(&mut self) {
        let ctx = crate::shorts::Ctx {
            gpu: &self.gpu,
            montages: self.settings.recording.folder.join("Montages"),
            youtube: &self.youtube,
        };
        let (changed, effects) = self.short_ui.tick(&ctx);
        self.short_effects(effects);
        if changed {
            self.refresh_short();
        }
    }

    fn short_effects(&mut self, effects: Vec<crate::shorts::Effect>) {
        use crate::shorts::Effect;
        for effect in effects {
            match effect {
                Effect::Toast(text, error) => self.toast(text, error),
                Effect::SaveTemplates(templates, default) => {
                    self.settings.clips.short_templates = templates;
                    self.settings.clips.short_default = default;
                    self.settings.save(&self.paths.settings());
                }
                Effect::OpenEditor(path, montage) => {
                    if let Some(w) = self.window() {
                        w.set_short_open(false);
                    }
                    self.clips_ui.stop_playback();
                    let ctx = montage_ctx(
                        &self.gpu,
                        &self.settings,
                        &self.clipper.library,
                        self.files_being_written(),
                    );
                    self.montage_ui.edit_file(&ctx, path, *montage);
                    self.refresh_montages();
                    if let Some(w) = self.window() {
                        w.set_clips_open(false);
                        w.set_automation_open(false);
                        w.set_montage_open(true);
                    }
                }
                Effect::ConnectYouTube => {
                    if let Some(w) = self.window() {
                        w.set_short_open(false);
                    }
                    self.short_ui.close();
                    // Open on the YouTube destination, where Connect YouTube is.
                    if let Some(i) =
                        self.settings.destinations.iter().position(|d| {
                            d.stream.service == Service::YouTube && !d.is_vertical_feed()
                        })
                    {
                        self.dest_selected = Some(i);
                    }
                    self.open_stream_settings();
                }
            }
        }
    }

    pub fn short_action(&mut self, field: &str, index: i32, value: f32) {
        if field == "close" {
            self.short_ui.close();
            return;
        }
        let ctx = crate::shorts::Ctx {
            gpu: &self.gpu,
            montages: self.settings.recording.folder.join("Montages"),
            youtube: &self.youtube,
        };
        let effects = self.short_ui.action(&ctx, field, index, value);
        self.short_effects(effects);
        self.refresh_short();
    }

    pub fn short_text(&mut self, field: &str, text: &str) {
        let ctx = crate::shorts::Ctx {
            gpu: &self.gpu,
            montages: self.settings.recording.folder.join("Montages"),
            youtube: &self.youtube,
        };
        let effects = self.short_ui.text(&ctx, field, text);
        self.short_effects(effects);
        self.refresh_short();
    }

    /// Sends the grid's scrub preview: the hovered entry's frames once they are made.
    fn push_clip_scrub(&self) {
        let Some(w) = self.window() else { return };
        let (index, frames) = match (&self.clips_ui.hovered, &self.clips_ui.scrub) {
            (Some(h), Some((p, frames))) if h == p => (
                self.clips_ui
                    .visible
                    .iter()
                    .position(|v| v == p)
                    .map_or(-1, |i| i as i32),
                frames.clone(),
            ),
            _ => (-1, Vec::new()),
        };
        w.set_clip_scrub(crate::ui::ClipScrub {
            index,
            frames: ModelRc::new(VecModel::from(frames)),
        });
    }

    /// The library the Clips view is listing.
    fn shown_library(&self) -> &estream_clips::Library {
        if self.showing_recordings() {
            &self.recordings
        } else {
            &self.clipper.library
        }
    }

    fn shown_library_mut(&mut self) -> &mut estream_clips::Library {
        if self.showing_recordings() {
            &mut self.recordings
        } else {
            &mut self.clipper.library
        }
    }

    /// Rescans the recording folder (reopening it if the folder setting changed).
    fn refresh_recordings(&mut self) {
        if self.recordings.root() == self.settings.recording.folder {
            self.recordings.refresh();
        } else {
            self.recordings = estream_clips::Library::open_flat(&self.settings.recording.folder);
        }
    }

    /// Files a running recording is still writing.
    fn recording_in_progress(&self, path: &std::path::Path) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|r| r.paths().any(|p| p == path))
            || self.source_file_open(path)
    }

    /// The files being written now, for the pickers that leave them out.
    fn files_being_written(&self) -> Vec<PathBuf> {
        let canvases = self.recording.iter().flat_map(|r| r.paths());
        let sources = self.recorded_sources().map(|r| r.path.as_path());
        canvases.chain(sources).map(|p| p.to_path_buf()).collect()
    }

    /// What a clip or recording is called: its title, or a recording's file name.
    fn entry_title(&self, clip: &estream_clips::Clip) -> String {
        if clip.meta.title.is_none() && self.recordings.get(&clip.path).is_some() {
            return clip.path.file_stem().map_or_else(
                || "Recording".into(),
                |s| recording_title(&s.to_string_lossy()),
            );
        }
        clip.meta.display_title()
    }

    /// Picks up a recording's (or a bare clip's) finished details and starts the next one of
    /// the shown library that needs them.
    fn tick_recording_details(&mut self) -> bool {
        let mut changed = false;
        let recordings = self.showing_recordings();
        if let Some((path, details)) = self.clips_ui.poll_details() {
            // A clip file with no sidecar (one copied or moved into the Clips folder): its
            // length and thumbnail come from the file, like a recording's.
            let clip = self.clipper.library.get(&path).map(|c| c.meta.clone());
            match details {
                Ok(meta) if clip.is_some() => {
                    // Only while it still has no length: a clip being saved gets its own sidecar.
                    if let Some(old) = clip.filter(|c| c.duration <= 0.0) {
                        let meta = estream_clips::ClipMeta {
                            game: old
                                .game
                                .or(meta.game.clone())
                                .or_else(|| self.game_folder_of(&path)),
                            title: old.title,
                            favorite: old.favorite,
                            tags: old.tags,
                            created: old.created,
                            ..meta
                        };
                        let length = meta.duration;
                        if let Err(e) = self.clipper.library.add(&path, meta) {
                            tracing::warn!(error = %e, "couldn't save a clip's details");
                        }
                        if self.clips_ui.selected.as_ref() == Some(&path) {
                            self.clips_ui.select(Some((&path, length)));
                        }
                        changed = true;
                    }
                }
                Ok(meta) => {
                    // Keep what the user set meanwhile (title, favorite, tags).
                    let meta = match self.recordings.get(&path) {
                        Some(c) => estream_clips::ClipMeta {
                            title: c.meta.title.clone(),
                            favorite: c.meta.favorite,
                            tags: c.meta.tags.clone(),
                            ..meta
                        },
                        None => meta,
                    };
                    let length = meta.duration;
                    if let Err(e) = self.recordings.add(&path, meta) {
                        tracing::warn!(error = %e, "couldn't save a recording's details");
                    }
                    if self.clips_ui.selected.as_ref() == Some(&path) {
                        self.clips_ui.select(Some((&path, length)));
                    }
                    changed = true;
                }
                Err(e) => {
                    tracing::warn!(error = %e, path = %path.display(), "couldn't read a recording")
                }
            }
        }
        if !self.clips_ui.details_busy() {
            let next = if recordings {
                self.recordings
                    .clips()
                    .iter()
                    .filter(|c| c.meta.duration <= 0.0)
                    .map(|c| c.path.clone())
                    .find(|p| {
                        !self.clips_ui.details_failed.contains(p) && !self.recording_in_progress(p)
                    })
            } else {
                // Skips files written in the last half minute: a clip may still be saving.
                let settled = |p: &std::path::Path| {
                    std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age >= Duration::from_secs(30))
                };
                self.clipper
                    .library
                    .clips()
                    .iter()
                    .filter(|c| c.meta.duration <= 0.0)
                    .map(|c| c.path.clone())
                    .find(|p| !self.clips_ui.details_failed.contains(p) && settled(p))
            };
            if let Some(path) = next {
                self.clips_ui.start_details(path);
            }
        }
        changed
    }

    fn open_clips(&mut self) {
        self.clips_ui.recordings = self.settings.clips.library_recordings;
        self.clips_ui.list = self.settings.clips.library_list;
        self.clipper.library.refresh();
        self.refresh_recordings();
        self.clips_ui.refreshed_at = Instant::now();
        self.refresh_clips();
        if let Some(w) = self.window() {
            w.set_automation_open(false);
            w.set_clips_open(true);
        }
    }

    /// While the Clips view is open: frame previews, trims, and a rescan every 30 s.
    fn tick_clips_view(&mut self) {
        let Some(w) = self.window() else { return };
        // Another clip was selected, or the view closed, with a title still being typed.
        let typed_for = self.clips_ui.title_draft.as_ref().map(|(p, _)| p);
        if typed_for.is_some()
            && (!w.get_clips_open() || typed_for != self.clips_ui.selected.as_ref())
        {
            self.save_clip_title();
        }
        if !w.get_clips_open() {
            // Left the Clips view (however it closed): stop playback and free the file.
            self.clips_ui.stop_playback();
            self.set_clip_fullscreen(false);
            return;
        }
        if self.clips_ui.selected.is_none() {
            self.set_clip_fullscreen(false);
        }
        let duration = self.selected_clip_duration();
        if self.clips_ui.tick_player(&self.gpu, duration) {
            w.set_clip_player(self.clips_ui.player_state());
        }
        let (mut changed, done) = self.clips_ui.poll();
        if let Some(done) = done {
            self.trim_finished(done);
            changed = true;
        }
        if self.clips_ui.refreshed_at.elapsed() >= Duration::from_secs(30) {
            self.clips_ui.refreshed_at = Instant::now();
            self.clipper.library.refresh();
            self.refresh_recordings();
            changed = true;
        }
        changed |= self.tick_recording_details();
        let cache = self.paths.clip_previews();
        let hovered = self.clips_ui.hovered.clone();
        if self.clips_ui.poll_scrub(&cache, hovered.as_deref()) {
            self.push_clip_scrub();
        }
        if changed {
            self.refresh_clips();
        }
    }

    /// Shows the selected clip over the whole screen, or puts the window back as it was.
    fn set_clip_fullscreen(&mut self, on: bool) {
        if on == self.clip_fullscreen.is_some() || (on && self.clips_ui.selected.is_none()) {
            return;
        }
        let Some(w) = self.window() else { return };
        let was_fullscreen = match self.clip_fullscreen.take() {
            Some((_, was)) => was,
            None => {
                let was = w.window().is_fullscreen();
                self.clip_fullscreen = Some((window_state(w.window()), was));
                was
            }
        };
        w.window().set_fullscreen(on || was_fullscreen);
        w.set_clip_fullscreen(on);
    }

    /// The selected clip's or recording's length in seconds (0 when none).
    fn selected_clip_duration(&self) -> f64 {
        self.clips_ui
            .selected
            .as_ref()
            .and_then(|p| self.shown_library().get(p))
            .map_or(0.0, |c| c.meta.duration)
    }

    /// The in-app player's actions. Returns `false` for other actions.
    fn clip_player_action(&mut self, field: &str, index: usize, value: f32) -> bool {
        let monitor = self.monitor_device();
        let duration = self.selected_clip_duration();
        match field {
            "play-toggle" => self.clips_ui.play_toggle(&monitor),
            "seek" => self.clips_ui.seek(value as f64, true, &monitor),
            "seek-done" => self.clips_ui.seek_done(),
            "seek-by" => self.clips_ui.seek_by(value as f64, duration, &monitor),
            "seek-event" => {
                let event = self
                    .clips_ui
                    .selected
                    .as_ref()
                    .and_then(|p| self.shown_library().get(p))
                    .and_then(|c| c.meta.events.get(index))
                    .map(|e| (e.at, e.kind.window()));
                if let Some((at, (pre, post))) = event {
                    // In a recording, a marker is also where a clip starts: trim around it, so
                    // "Save as new clip" saves that moment.
                    if self.showing_recordings() && duration > 0.0 {
                        // Out to the end first, so the old Out can't hold the new In back.
                        self.clips_ui.set_trim(true, duration, duration);
                        self.clips_ui.set_trim(false, (at - pre).max(0.0), duration);
                        self.clips_ui
                            .set_trim(true, (at + post).min(duration), duration);
                        self.refresh_clips();
                    }
                    let to = (at - crate::clips::TICK_LEAD).max(0.0);
                    self.clips_ui.seek(to, false, &monitor);
                }
            }
            "volume" => self.clips_ui.set_volume(value),
            "mute" => self.clips_ui.toggle_mute(),
            // value 0: the full mix; 1: toggle track `index` of the Hear row (after the mix).
            "audio-track" => self
                .clips_ui
                .choose_audio_track((value > 0.5).then_some(index + 1)),
            _ => return false,
        }
        if let Some(w) = self.window() {
            w.set_clip_player(self.clips_ui.player_state());
        }
        true
    }

    /// The order of the tab shown.
    fn library_sort(&self) -> crate::clips::LibrarySort {
        if self.showing_recordings() {
            self.settings.clips.recordings_sort
        } else {
            self.settings.clips.library_sort
        }
    }

    fn refresh_clips(&mut self) {
        use crate::clips::{
            ClipFilter, LibrarySort, filter_index, format_length, format_size, format_when,
        };
        use crate::ui::{ClipRow, ClipsForm};
        use estream_clips::library::Trigger;
        let Some(w) = self.window() else { return };
        let games = self.clipper.library.games();
        let game_index = filter_index(&mut self.clips_ui.game_filter, &games);
        let game = self.clips_ui.game_filter.clone();
        let search = self.clips_ui.search.clone();
        let kind = self.clips_ui.kind_filter;
        let recordings = self.showing_recordings();
        // Recordings aren't sorted by game; the game filter is hidden for them.
        let game = game.filter(|_| !recordings);
        let all_tags = self.shown_library().tags();
        let tag_index = filter_index(&mut self.clips_ui.tag_filter, &all_tags);
        let tag = self.clips_ui.tag_filter.clone();
        let filter = ClipFilter {
            search: &search,
            game: game.as_deref(),
            // Recordings offer only all and favorites.
            kind: if recordings && kind == 1 { 3 } else { kind },
            tag: tag.as_deref(),
        };
        let mut total = 0;
        let mut shown: Vec<(estream_clips::Clip, String)> = self
            .shown_library()
            .clips()
            .iter()
            .filter(|c| !self.recording_in_progress(&c.path))
            .inspect(|_| total += 1)
            .map(|c| (c, self.entry_title(c)))
            .filter(|(c, title)| filter.matches(c, title))
            .map(|(c, title)| (c.clone(), title))
            .collect();
        let sort = self.library_sort();
        sort.apply(&mut shown);
        // Gone, or hidden by the search or a filter: its details close.
        if self
            .clips_ui
            .selected
            .as_ref()
            .is_some_and(|p| shown.iter().all(|(c, _)| c.path != *p))
        {
            if self.store_clip_title() {
                // The new title can change what matches.
                return self.refresh_clips();
            }
            self.clips_ui.select(None);
            self.set_clip_fullscreen(false);
        }
        self.clips_ui.visible = shown.iter().map(|(c, _)| c.path.clone()).collect();
        self.clips_ui.retain_picked();
        // One left over from a selection isn't a selection.
        if self.clips_ui.selected.is_none() && !self.clips_ui.multi() {
            self.clips_ui.picked.clear();
        }
        let matches = if self.clips_ui.filtering() {
            format!(
                "{} of {total} {}s",
                shown.len(),
                if recordings { "recording" } else { "clip" }
            )
        } else {
            String::new()
        };
        let picked = self.clips_ui.picked.clone();
        let rows: Vec<ClipRow> = shown
            .into_iter()
            .map(|(c, title)| {
                let thumb = c.thumbnail.as_ref().and_then(|t| self.clips_ui.thumb(t));
                // A recording's length shows once its details are worked out.
                let pending = recordings && c.meta.duration <= 0.0;
                ClipRow {
                    title: title.into(),
                    game: c.meta.game.clone().unwrap_or_default().into(),
                    when: format_when(c.meta.created).into(),
                    length: if pending {
                        "…".into()
                    } else {
                        format_length(c.meta.duration).into()
                    },
                    has_thumb: thumb.is_some(),
                    thumb: thumb.unwrap_or_default(),
                    favorite: c.meta.favorite,
                    auto: c.meta.trigger == Trigger::Auto,
                    tags: c.meta.tags.join(" · ").into(),
                    size: format_size(c.size).into(),
                    picked: picked.len() > 1 && picked.contains(&c.path),
                }
            })
            .collect();
        let selected = self.clips_ui.selected.clone();
        let index = selected
            .as_ref()
            .and_then(|p| self.clips_ui.visible.iter().position(|v| v == p))
            .map_or(-1, |i| i as i32);
        let clip = selected.as_ref().and_then(|p| self.shown_library().get(p));
        let lib = self.shown_library();
        // Tags to offer: in use elsewhere, not on the selected entry (all of them for a
        // selection), a few at most.
        let multi = self.clips_ui.multi();
        let suggestions: Vec<String> = all_tags
            .iter()
            .filter(|t| multi || clip.is_none_or(|c| !c.meta.has_tag(t)))
            .take(8)
            .cloned()
            .collect();
        let summary = if recordings {
            let count = match self.clips_ui.visible.len() {
                1 => "1 recording".to_owned(),
                n => format!("{n} recordings"),
            };
            format!("{count} · {}", format_size(lib.total_size(|_| true)))
        } else {
            let count = match lib.clips().len() {
                1 => "1 clip".to_owned(),
                n => format!("{n} clips"),
            };
            format!(
                "{count} · {} (automatic {} of {:.0} GB)",
                format_size(lib.total_size(|_| true)),
                format_size(lib.total_size(|c| c.meta.trigger == Trigger::Auto)),
                self.settings.clips.storage_cap_gb
            )
        };
        let events = clip
            .map(|c| {
                c.meta
                    .events
                    .iter()
                    .map(|m| format!("{} {}", m.kind.label(), format_length(m.at)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default();
        let ticks: Vec<crate::ui::ClipTick> = clip
            .map(|c| {
                c.meta
                    .events
                    .iter()
                    .map(|m| crate::ui::ClipTick {
                        at: m.at as f32,
                        label: format!("{} {}", m.kind.label(), format_length(m.at)).into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let subtitle = clip
            .map(|c| {
                let mut parts = Vec::new();
                if let Some(g) = &c.meta.game {
                    parts.push(g.clone());
                }
                parts.push(format_when(c.meta.created));
                if c.meta.duration > 0.0 {
                    parts.push(format_length(c.meta.duration));
                }
                parts.push(format_size(c.size));
                if c.meta.trigger == Trigger::Auto {
                    parts.push("auto-clip".into());
                }
                parts.join(" · ")
            })
            .unwrap_or_default();
        let strings = |v: Vec<String>| {
            ModelRc::new(VecModel::from(
                v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
            ))
        };
        w.set_clips_form(ClipsForm {
            items: ModelRc::new(VecModel::from(rows)),
            games: strings(
                std::iter::once("All games".to_owned())
                    .chain(games)
                    .collect(),
            ),
            game_filter: game_index as i32,
            kind_filter: self.clips_ui.kind_filter as i32,
            list: self.clips_ui.list,
            tags: strings(
                std::iter::once("All tags".to_owned())
                    .chain(all_tags.iter().cloned())
                    .collect(),
            ),
            tag_filter: tag_index as i32,
            sort: LibrarySort::ALL
                .iter()
                .position(|s| *s == sort)
                .unwrap_or(0) as i32,
            matches: matches.into(),
            search: self.clips_ui.search.clone().into(),
            selected: index,
            picked_count: self.clips_ui.picked.len() as i32,
            clip_tags: strings(clip.map(|c| c.meta.tags.clone()).unwrap_or_default()),
            tag_suggestions: strings(suggestions),
            title: clip.map(|c| self.entry_title(c)).unwrap_or_default().into(),
            key: clip
                .map(|c| c.path.to_string_lossy().into_owned())
                .unwrap_or_default()
                .into(),
            recordings,
            subtitle: subtitle.into(),
            events: events.into(),
            ticks: ModelRc::new(VecModel::from(ticks)),
            favorite: clip.is_some_and(|c| c.meta.favorite),
            duration: clip.map_or(0.0, |c| c.meta.duration as f32),
            trim_in: self.clips_ui.trim_in as f32,
            trim_out: self.clips_ui.trim_out as f32,
            trim_mode: i32::from(self.clips_ui.precise),
            has_preview: self.clips_ui.preview.is_some(),
            preview: self.clips_ui.preview.clone().unwrap_or_default(),
            progress: self.clips_ui.trim_progress().unwrap_or(-1.0),
            summary: summary.into(),
        });
    }

    pub fn clips_action(&mut self, field: &str, index: i32, value: f32) {
        let i = index.max(0) as usize;
        let at = |s: &Self| s.clips_ui.visible.get(i).cloned();
        let duration =
            |s: &Self, p: &PathBuf| s.shown_library().get(p).map_or(0.0, |c| c.meta.duration);
        let noun = if self.showing_recordings() {
            "recording"
        } else {
            "clip"
        };
        if self.clip_player_action(field, i, value) {
            return;
        }
        match field {
            // value: 1 fills the screen, 0 goes back.
            "fullscreen" => self.set_clip_fullscreen(value > 0.5),
            "close" => {
                self.clips_ui.cancel_trim();
                self.clips_ui.stop_playback();
            }
            // value: 0 plain click, 1 Ctrl (add or remove), 2 Shift (range from the selected).
            "select" => {
                let (ctrl, shift) = (value.round() as i32 == 1, value.round() as i32 == 2);
                let next = self.clips_ui.pick(i, ctrl, shift);
                if !shift {
                    match next {
                        Some(p) => {
                            let d = duration(self, &p);
                            self.clips_ui.select(Some((&p, d)));
                        }
                        None => self.clips_ui.select(None),
                    }
                }
            }
            "pick-all" => {
                self.clips_ui.picked = self.clips_ui.visible.clone();
                if self.clips_ui.selected.is_none()
                    && let Some(p) = self.clips_ui.visible.first().cloned()
                {
                    let d = duration(self, &p);
                    self.clips_ui.select(Some((&p, d)));
                }
            }
            "pick-clear" => {
                self.clips_ui.picked = self.clips_ui.selected.iter().cloned().collect();
            }
            "pick-favorite" => {
                let on = value > 0.5;
                for p in self.clips_ui.picked.clone() {
                    if let Err(e) = self.shown_library_mut().update(&p, |m| m.favorite = on) {
                        self.toast(format!("Couldn't save: {e}"), true);
                        break;
                    }
                }
            }
            "pick-montage" => {
                let clips: Vec<PathBuf> = self
                    .clips_ui
                    .picked
                    .iter()
                    .filter(|p| self.clipper.library.get(p).is_some())
                    .cloned()
                    .collect();
                self.open_montage_with(clips);
                return;
            }
            "pick-delete" => {
                let picked = std::mem::take(&mut self.clips_ui.picked);
                if picked.iter().any(|p| self.clips_ui.playing_file(p)) {
                    self.clips_ui.stop_playback();
                }
                let (kept, failed) = self.delete_entries(&picked);
                let deleted = picked.len() - failed.len();
                self.clips_ui.select(None);
                if failed.is_empty() {
                    self.toast(
                        format!("Deleted {deleted} {noun}s{}", crate::shell::in_trash(kept)),
                        false,
                    );
                } else {
                    self.toast(
                        format!(
                            "Deleted {deleted}; couldn't delete {}: {}",
                            failed.len(),
                            failed.join("; ")
                        ),
                        true,
                    );
                }
            }
            "hover" => {
                let path = at(self);
                if value > 0.5 {
                    let d = path.as_ref().map_or(0.0, |p| duration(self, p));
                    self.clips_ui.hovered = path.clone();
                    let cache = self.paths.clip_previews();
                    self.clips_ui.hover(path.as_deref().map(|p| (p, d)), &cache);
                } else if path.is_some() && self.clips_ui.hovered == path {
                    // Leaving this entry (an enter on the next may already have come).
                    self.clips_ui.hovered = None;
                    self.clips_ui.hover(None, &self.paths.clip_previews());
                }
                self.push_clip_scrub();
                return; // no rebuild: it would recreate the tiles under the pointer
            }
            "tab" => {
                let recordings = i == 1;
                if recordings != self.clips_ui.recordings {
                    self.clips_ui.recordings = recordings;
                    self.clips_ui.kind_filter = 0;
                    self.clips_ui.tag_filter = None;
                    self.clips_ui.picked.clear();
                    self.clips_ui.select(None);
                    if recordings {
                        self.refresh_recordings();
                    }
                    self.settings.clips.library_recordings = recordings;
                    self.settings.save(&self.paths.settings());
                }
            }
            "view" => {
                self.clips_ui.list = i == 1;
                self.settings.clips.library_list = self.clips_ui.list;
                self.settings.save(&self.paths.settings());
            }
            // The lists start with "All …".
            "filter-game" => {
                self.clips_ui.game_filter = i
                    .checked_sub(1)
                    .and_then(|i| self.clipper.library.games().get(i).cloned());
            }
            "filter-kind" => self.clips_ui.kind_filter = i,
            "filter-tag" => {
                self.clips_ui.tag_filter = i
                    .checked_sub(1)
                    .and_then(|i| self.shown_library().tags().get(i).cloned());
            }
            "filter-clear" => self.clips_ui.clear_filters(),
            "sort" => {
                let sort = crate::clips::LibrarySort::ALL
                    .get(i)
                    .copied()
                    .unwrap_or_default();
                if self.showing_recordings() {
                    self.settings.clips.recordings_sort = sort;
                } else {
                    self.settings.clips.library_sort = sort;
                }
                self.settings.save(&self.paths.settings());
            }
            "play" => {
                // Double-click on a tile: select it and play it here.
                if let Some(p) = at(self) {
                    if self.clips_ui.selected.as_ref() != Some(&p) {
                        let d = duration(self, &p);
                        self.clips_ui.select(Some((&p, d)));
                    }
                    if !self.clips_ui.playing_file(&p) {
                        self.clips_ui.play_toggle(&self.monitor_device());
                    }
                }
            }
            "open-external" => {
                if let Some(p) = at(self) {
                    self.clips_ui.stop_playback();
                    if let Err(e) = crate::shell::open(&p) {
                        self.toast(format!("Couldn't open the {noun}: {e}"), true);
                    }
                }
            }
            "reveal" => {
                if let Some(p) = at(self)
                    && let Err(e) = crate::shell::reveal(&p)
                {
                    self.toast(format!("Couldn't open the folder: {e}"), true);
                }
            }
            "open-folder" => {
                let root = self.shown_library().root().to_path_buf();
                let _ = std::fs::create_dir_all(&root);
                if let Err(e) = crate::shell::open(&root) {
                    self.toast(format!("Couldn't open the folder: {e}"), true);
                }
            }
            "copy" => {
                if let Some(p) = at(self) {
                    match crate::shell::copy_file(&p) {
                        Ok(()) => self.toast(
                            format!("Copied the {noun} — paste it into a chat or folder"),
                            false,
                        ),
                        Err(e) => self.toast(format!("Couldn't copy the {noun}: {e}"), true),
                    }
                }
            }
            "delete" => {
                if let Some(p) = at(self) {
                    if self.clips_ui.playing_file(&p) {
                        self.clips_ui.stop_playback();
                    }
                    let (kept, failed) = self.delete_entries(&[p]);
                    if failed.is_empty() {
                        self.clips_ui.select(None);
                        self.clips_ui.picked.clear();
                        let place = crate::shell::in_trash(kept);
                        self.toast(format!("Deleted the {noun}{place}"), false);
                    } else {
                        let why = failed.join("; ");
                        self.toast(format!("Couldn't delete the {noun}: {why}"), true);
                    }
                }
            }
            "favorite" => {
                if let Some(p) = at(self)
                    && let Err(e) = self
                        .shown_library_mut()
                        .update(&p, |m| m.favorite = !m.favorite)
                {
                    self.toast(format!("Couldn't save: {e}"), true);
                }
            }
            "trim-in" | "trim-out" => {
                if let Some(p) = self.clips_ui.selected.clone() {
                    let d = duration(self, &p);
                    self.clips_ui.set_trim(field == "trim-out", value as f64, d);
                    // With the player open, show the new trim point in it.
                    if self.clips_ui.playing_file(&p) {
                        let t = if field == "trim-out" {
                            self.clips_ui.trim_out
                        } else {
                            self.clips_ui.trim_in
                        };
                        self.clips_ui.seek(t, true, &self.monitor_device());
                    }
                }
            }
            "trim-mode" => self.clips_ui.precise = i == 1,
            "trim-new" | "trim-replace" => {
                let Some(source) = self.clips_ui.selected.clone() else {
                    return;
                };
                let replace = field == "trim-replace";
                if replace {
                    // The replaced file must not be open.
                    self.clips_ui.stop_playback();
                }
                let output = if replace {
                    source.clone()
                } else {
                    // New clips go to the clip library, also when cut from a recording.
                    let clip = self.shown_library().get(&source);
                    let game = clip.and_then(|c| c.meta.game.clone());
                    let title = format!(
                        "{} (trimmed)",
                        clip.map(|c| self.entry_title(c)).unwrap_or_default()
                    );
                    self.clipper.library.new_clip_path(
                        game.as_deref(),
                        chrono::Utc::now(),
                        &title,
                        "mp4",
                    )
                };
                self.clips_ui.start_trim(source, output, replace);
            }
            "trim-cancel" => self.clips_ui.cancel_trim(),
            "make-montage" => {
                self.open_montages(true);
                return;
            }
            "make-short" => {
                if let Some(p) = at(self) {
                    self.open_short(p);
                }
                return;
            }
            _ => {}
        }
        self.refresh_clips();
    }

    pub fn clips_text(&mut self, field: &str, text: &str) {
        match field {
            "search" => self.clips_ui.search = text.to_owned(),
            "title" => {
                if let Some(p) = self.clips_ui.selected.clone() {
                    self.clips_ui.title_draft = Some((p, text.to_owned()));
                    self.save_clip_title();
                }
                return;
            }
            // Typing in the title field; saved when it is left.
            "title-draft" => {
                self.clips_ui.title_draft =
                    self.clips_ui.selected.clone().map(|p| (p, text.to_owned()));
                return;
            }
            "title-save" => {
                self.save_clip_title();
                return;
            }
            "tag-add" | "tag-remove" | "pick-tag-add" | "pick-tag-remove" => {
                let tag = text.trim().to_owned();
                if tag.is_empty() {
                    return;
                }
                let add = field.ends_with("add");
                let targets: Vec<PathBuf> = if field.starts_with("pick-") {
                    self.clips_ui.picked.clone()
                } else {
                    self.clips_ui.selected.iter().cloned().collect()
                };
                for p in targets {
                    let result = self.shown_library_mut().update(&p, |m| {
                        if add {
                            m.add_tag(&tag);
                        } else {
                            m.remove_tag(&tag);
                        }
                    });
                    if let Err(e) = result {
                        self.toast(format!("Couldn't save the tag: {e}"), true);
                        break;
                    }
                }
            }
            _ => {}
        }
        self.refresh_clips();
    }

    /// A trim finished: list the new clip (or update the replaced one) with events shifted.
    fn trim_finished(&mut self, done: crate::clips::TrimDone) {
        use estream_clips::library::ClipMeta;
        let kept = match done.result {
            Ok(k) => k,
            Err(e) => {
                if !e.contains("cancelled") {
                    self.toast(format!("Couldn't trim the clip: {e}"), true);
                }
                return;
            }
        };
        let from_recording = self.recordings.get(&done.source).is_some();
        let Some((original, original_title)) = self
            .clipper
            .library
            .get(&done.source)
            .or_else(|| self.recordings.get(&done.source))
            .map(|c| (c.meta.clone(), self.entry_title(c)))
        else {
            return;
        };
        let events = original
            .events
            .iter()
            .filter(|m| m.at >= kept.start && m.at <= kept.end + 0.05)
            .map(|m| estream_clips::ClipMark {
                kind: m.kind.clone(),
                at: m.at - kept.start,
            })
            .collect();
        let duration = (kept.end - kept.start).max(0.0);
        let thumb_at = duration / 2.0;
        if done.replaced {
            let library = if from_recording {
                // The marker file follows the trim, so montage scans stay right.
                if let Some(mut markers) = estream_clips::markers::Markers::load(&done.output) {
                    markers
                        .markers
                        .retain(|m| m.at >= kept.start && m.at <= kept.end + 0.05);
                    markers.markers.iter_mut().for_each(|m| m.at -= kept.start);
                    if let Err(e) = markers.save(&done.output) {
                        tracing::warn!(error = %e, "couldn't update the recording markers");
                    }
                }
                &mut self.recordings
            } else {
                &mut self.clipper.library
            };
            let result = library.update(&done.output, |m| {
                m.events = events;
                m.duration = duration;
            });
            library.reload(&done.output);
            if let Err(e) = result {
                self.toast(
                    format!("Trimmed, but couldn't update its details: {e}"),
                    true,
                );
            }
        } else {
            let meta = ClipMeta {
                events,
                duration,
                created: chrono::Utc::now(),
                trigger: estream_clips::Trigger::Manual,
                title: Some(format!("{original_title} (trimmed)")),
                ..original
            };
            if let Err(e) = self.clipper.library.add(&done.output, meta) {
                self.toast(format!("Couldn't add the trimmed clip: {e}"), true);
                return;
            }
        }
        // A new thumbnail, made in the background like a fresh clip's.
        self.clipper.make_thumbnail(done.output.clone(), thumb_at);
        // A clip cut from a recording lands in the clip library; the recording stays selected.
        if done.replaced || !from_recording {
            self.clips_ui.select(Some((&done.output, duration)));
        }
        self.toast(
            match (done.replaced, from_recording) {
                (true, recording) => {
                    let what = if recording { "Recording" } else { "Clip" };
                    let place = if done.original_kept {
                        format!(" (the original is in the {})", crate::shell::TRASH)
                    } else {
                        String::new()
                    };
                    format!("{what} trimmed{place}")
                }
                (false, true) => "Saved as a new clip (find it under All clips)".into(),
                (false, false) => "Trimmed clip saved".into(),
            },
            false,
        );
    }

    /// Opens the file manager at the last saved recording (or the recording folder).
    fn reveal_output(&mut self) {
        let file = self.last_output.clone().filter(|p| p.exists());
        let result = match &file {
            Some(f) => crate::shell::reveal(f),
            None => crate::shell::open(&self.settings.recording.folder),
        };
        if let Err(e) = result {
            self.toast(format!("Couldn't open the folder: {e}"), true);
        }
    }

    /// Updates the record button, timer and status message; surfaces encoder failures.
    fn update_outputs(&mut self) {
        let Some(w) = self.window() else { return };
        let failed = self
            .recording
            .as_ref()
            .and_then(|r| r.canvas_stats())
            .and_then(|s| s.error.lock().ok().and_then(|e| e.clone()));
        if let Some(error) = failed {
            if let (Some(engine), Some(rec)) = (&self.engine, self.recording.take()) {
                let _ = rec.stop(engine);
            }
            self.toast(format!("Recording stopped: {error}"), true);
        }
        self.tick_source_recs(&w);
        self.update_stream();
        w.set_recording(self.recording.is_some());
        w.set_record_sources_only(self.settings.recording.sources_only);
        w.set_replay_active(self.replay.is_some());
        // Clip mode buffers too, so "Clip that" works with either.
        w.set_clip_ready(self.replay.is_some() || self.clipper.buffering());
        let Some(rec) = &self.recording else {
            let clips = match self.clipper.session_clips {
                0 => String::new(),
                1 => " · 1 clip".into(),
                n => format!(" · {n} clips"),
            };
            let sources = self.source_recs_status();
            let status = if !sources.is_empty() {
                sources
            } else if self.clipper.buffering() {
                let game = self.clipper.current_game().unwrap_or("waiting");
                format!("Clip mode · {game}{clips}")
            } else if self.replay.is_some() {
                format!("Replay buffer active{clips}")
            } else {
                String::new()
            };
            w.set_status_message(status.into());
            return;
        };
        if let Some(engine) = &self.engine {
            rec.poll(engine);
        }
        let secs = rec.elapsed().as_secs();
        w.set_record_time(
            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60).into(),
        );
        // The last source of a recording without a canvas just ended.
        let Some(stats) = rec.stats() else { return };
        let bytes = stats.bytes.load(std::sync::atomic::Ordering::Relaxed);
        let dropped = stats.dropped.load(std::sync::atomic::Ordering::Relaxed);
        let mbps = if secs > 0 {
            bytes as f64 * 8.0 / secs as f64 / 1e6
        } else {
            0.0
        };
        let encoder = stats.encoder.lock().map(|e| e.clone()).unwrap_or_default();
        w.set_status_message(
            format!(
                "● REC {:.1} MB · {mbps:.1} Mb/s · {dropped} dropped · {encoder}",
                bytes as f64 / 1e6
            )
            .into(),
        );
    }

    /// Go Live state and timer, per-destination failures, the live panel and the status bar.
    fn update_stream(&mut self) {
        use estream_media::StreamState;
        use std::sync::atomic::Ordering::Relaxed;
        self.sync_end_armed();
        let Some(w) = self.window() else { return };
        if let (Some(engine), Some(stream)) = (&self.engine, &mut self.stream) {
            stream.poll(engine);
        }
        // The canvas tabs say which canvas is live.
        if let Some(engine) = &self.engine {
            self.refresh_canvases(&w, &engine.snapshot());
        }

        // Report each destination's failure once; the others keep going.
        let mut failures = Vec::new();
        if let Some(stream) = &self.stream {
            for (k, live) in stream.destinations().iter().enumerate() {
                if let (Some(error), Some(d)) = (live.error(), self.stream_dests.get_mut(k))
                    && !d.error_shown
                {
                    d.error_shown = true;
                    failures.push((d.config, live.name().to_string(), error));
                }
            }
        }
        for (config, name, error) in failures {
            let service = self
                .settings
                .destinations
                .get(config)
                .map_or(Service::Custom, |d| d.stream.service);
            match (refused_reason(service, &error), service.key_page()) {
                (Some(reason), _) if service.key_changes() => self.toast_with_action(
                    reason.into(),
                    true,
                    "Paste new key",
                    ToastAction::NewKey(config),
                ),
                (Some(reason), Some(page)) => self.toast_with_action(
                    reason.into(),
                    true,
                    "Open Live Producer",
                    ToastAction::OpenUrl(page.into()),
                ),
                _ => self.toast(format!("{name}: {error}"), true),
            }
        }
        self.check_live_sounds();
        // Everything ended (stopped or failed): the stream is over.
        if self.stream.as_ref().is_some_and(|s| !s.is_active()) {
            if let (Some(engine), Some(stream)) = (&self.engine, self.stream.take()) {
                stream.stop_in_background(engine);
            }
            self.stream_dests.clear();
        }

        // Per-destination rows for every configured destination.
        let mut rows: Vec<LiveRow> = self
            .settings
            .destinations
            .iter()
            .map(|d| LiveRow {
                name: d.name.clone().into(),
                state: 0,
                info: "Off".into(),
                health: 0,
                viewers: -1,
                included: d.enabled,
            })
            .collect();
        let mut summary = Vec::new();
        let (mut any_live, mut any_connecting, mut worst) = (false, false, 0);
        let mut readings = Vec::new();
        if let Some(stream) = &self.stream {
            for (k, live) in stream.destinations().iter().enumerate() {
                let Some(tracked) = self.stream_dests.get_mut(k) else {
                    continue;
                };
                let stats = &live.stats;
                let bytes = stats.bytes.load(Relaxed);
                let (at, prev, _) = tracked.rate;
                let dt = at.elapsed().as_secs_f64();
                if dt >= 1.0 {
                    let kbps = bytes.saturating_sub(prev) as f64 * 8.0 / dt / 1000.0;
                    tracked.rate = (Instant::now(), bytes, kbps);
                }
                let kbps = tracked.rate.2;
                let encoder = stream.encoder_stats(k);
                let frames = encoder.map_or(0, |e| e.frames.load(Relaxed)).max(1);
                let dropped = stats.network.dropped.load(Relaxed)
                    + encoder.map_or(0, |e| e.dropped.load(Relaxed));
                let percent = dropped as f64 * 100.0 / frames as f64;
                let (state, health, info) = match live.state() {
                    StreamState::Live => {
                        any_live = true;
                        let congested = stats.network.queue_ms.load(Relaxed) > 300 || percent > 1.0;
                        summary.push(format!("{} {:.1} Mb/s", live.name(), kbps / 1000.0));
                        (
                            2,
                            if congested { 2 } else { 1 },
                            format!("Live · {kbps:.0} kb/s · {dropped} dropped ({percent:.1}%)"),
                        )
                    }
                    StreamState::Connecting => {
                        any_connecting = true;
                        summary.push(format!("{} connecting", live.name()));
                        let attempt = stats.network.attempt.load(Relaxed);
                        (
                            1,
                            2,
                            if attempt == 0 {
                                format!("Connecting to {}…", stats.destination)
                            } else {
                                format!(
                                    "Connecting (try {} of {})…",
                                    attempt + 1,
                                    estream_media::stream::FIRST_TRIES
                                )
                            },
                        )
                    }
                    StreamState::Reconnecting => {
                        summary.push(format!("{} reconnecting", live.name()));
                        (
                            3,
                            3,
                            format!(
                                "Reconnecting (attempt {})…",
                                stats.network.attempt.load(Relaxed)
                            ),
                        )
                    }
                    StreamState::Stopped => match live.error() {
                        Some(error) => {
                            let reason = self
                                .settings
                                .destinations
                                .get(tracked.config)
                                .and_then(|d| refused_reason(d.stream.service, &error));
                            (4, 3, reason.map_or(error, str::to_owned))
                        }
                        None => (0, 0, "Off".into()),
                    },
                };
                if state != 0 && state != 4 {
                    worst = worst.max(health);
                }
                readings.push(crate::deck_status::DestReading {
                    name: live.name().to_string(),
                    state,
                    health,
                    kbps,
                    dropped,
                    frames,
                    attempt: stats.network.attempt.load(Relaxed),
                });
                if let Some(row) = rows.get_mut(tracked.config) {
                    *row = LiveRow {
                        name: live.name().into(),
                        state,
                        info: info.into(),
                        health,
                        viewers: -1,
                        included: row.included,
                    };
                }
            }
        }
        self.youtube_status(&mut rows);
        self.announce_if_live(&rows);
        // Viewer counts for the live destinations (where the platform reports them).
        let targets = self
            .settings
            .destinations
            .iter()
            .zip(&rows)
            .filter(|(d, row)| row.state == 2 && !d.is_vertical_feed())
            .map(|(d, _)| (d.name.clone(), d.stream.service, d.channel.clone()))
            .collect();
        self.viewers.set_targets(targets);
        self.check_rumble_shows(&mut rows);
        // YouTube chat looks for the broadcast only while Clutch streams to YouTube.
        self.livechat.set_youtube_on_air(
            self.settings
                .destinations
                .iter()
                .zip(&rows)
                .any(|(d, row)| {
                    d.stream.service == Service::YouTube && (1..=3).contains(&row.state)
                }),
        );
        let mut total = None;
        // Per platform, for the channel variables; and the YouTube live video, for its likes.
        let (mut by_platform, mut video) = ([None::<u64>; 4], None);
        for (d, row) in self.settings.destinations.iter().zip(rows.iter_mut()) {
            if row.state == 2
                && let Some(n) = self.viewers.get(row.name.as_str())
            {
                row.viewers = n.min(i32::MAX as u64) as i32;
                *total.get_or_insert(0u64) += n;
                let at = match d.stream.service {
                    Service::YouTube => Some(0),
                    Service::Twitch => Some(1),
                    Service::Kick => Some(2),
                    Service::Rumble => Some(3),
                    _ => None,
                };
                if let Some(at) = at {
                    *by_platform[at].get_or_insert(0) += n;
                }
            }
            if row.state == 2 && d.stream.service == Service::YouTube && video.is_none() {
                video = self.viewers.video(row.name.as_str());
            }
        }
        w.set_viewers_total(total.map_or(-1, |n| n.min(i32::MAX as u64) as i32));
        let [youtube, twitch, kick, rumble] = by_platform;
        let mut changed = self.channel.set_viewers(youtube, twitch, kick, rumble);
        changed.extend(self.channel.tick(self.stream.is_some(), video));
        if let Some(data) = self.viewers.rumble() {
            changed.extend(self.channel.set_rumble(&data));
        }
        self.channel_changed(&changed);
        let active: Vec<LiveRow> = rows.iter().filter(|r| r.state != 0).cloned().collect();
        sync_model(&self.live_active_model, active);
        // The live panel's footer button: Go Live on every ticked destination, or while live,
        // start the ticked ones that are off.
        let start_count = rows
            .iter()
            .filter(|r| r.included && (self.stream.is_none() || r.state == 0 || r.state == 4))
            .count();
        w.set_live_start_count(start_count as i32);
        sync_model(&self.live_model, rows);

        let readout = crate::deck_status::readout(&readings);
        w.set_stream_totals(readout.totals.into());
        w.set_stream_worst(readout.worst.into());
        w.set_stream_attempt(readout.attempt);
        let Some(stream) = &self.stream else {
            w.set_stream_state(0);
            w.set_stream_health(0);
            w.set_stream_info("".into());
            return;
        };
        w.set_stream_state(if any_live {
            2
        } else if any_connecting {
            1
        } else {
            3
        });
        let secs = stream.elapsed().as_secs();
        w.set_stream_time(
            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60).into(),
        );
        w.set_stream_health(worst.max(1));
        w.set_stream_info(summary.join(" · ").into());
    }

    // ------------------------------------------------------------ settings dialog

    pub fn refresh_settings_form(&mut self) {
        let Some(w) = self.window() else { return };
        // Always show an editor when there is something to edit.
        if self
            .dest_selected
            .is_none_or(|i| i >= self.settings.destinations.len())
        {
            self.dest_selected = (!self.settings.destinations.is_empty()).then_some(0);
        }
        let (canvas_ids, canvas_labels) = self.canvas_choices();
        let index_of = |c: Option<CanvasId>| {
            c.and_then(|c| canvas_ids.iter().position(|x| *x == c))
                .unwrap_or(0) as i32
        };
        use estream_media::{AudioCodec, Container, Preset, RateControl, VideoCodec, encode};
        let r = &self.settings.recording;
        let encoders = encode::available(r.codec);
        let mut names = vec![SharedString::from("Automatic (best available)")];
        names.extend(encoders.iter().map(|e| encoder_choice(e, &self.gpu.gpus)));
        let encoder = encoders
            .iter()
            .position(|e| e.name == r.encoder)
            .map_or(0, |i| i + 1);
        let account = self.account_fields();
        let index = |v: usize| v as i32;
        let backups = crate::backups::list(&self.paths.backups());
        w.set_settings_form(SettingsForm {
            folder: r.folder.to_string_lossy().into_owned().into(),
            filename: r.filename.clone().into(),
            container: index(
                Container::ALL
                    .iter()
                    .position(|c| *c == r.container)
                    .unwrap_or(0),
            ),
            codec: index(
                VideoCodec::ALL
                    .iter()
                    .position(|c| *c == r.codec)
                    .unwrap_or(0),
            ),
            encoders: keep(&self.form_models.encoders, names),
            encoder: encoder as i32,
            rate_control: match r.rate_control {
                RateControl::Cbr => 0,
                RateControl::Vbr => 1,
                RateControl::ConstantQuality => 2,
            },
            bitrate: r.bitrate_kbps as f32,
            quality: r.quality as f32,
            keyframe: r.keyframe_seconds as f32,
            preset: match r.preset {
                Preset::Performance => 0,
                Preset::Balanced => 1,
                Preset::Quality => 2,
            },
            audio_codec: match r.audio_codec {
                AudioCodec::Aac => 0,
                AudioCodec::Opus => 1,
            },
            audio_bitrate: r.audio_bitrate_kbps as f32,
            tracks: r.tracks as i32,
            source_tracks: r.source_tracks,
            replay_seconds: r.replay_seconds as f32,
            source_size: r.source_size.index() as i32,
            source_rate: r.source_half_fps as i32,
            source_full_mix: r.source_full_mix,
            rec_sources_only: r.sources_only as i32,
            source_background: SOURCE_BACKGROUNDS
                .iter()
                .position(|c| *c == r.source_background)
                .map_or(-1, |i| i as i32),
            rec_size: r.size.index() as i32,
            rec_rate: r.half_fps as i32,
            replay_size: r.replay_size.index() as i32,
            replay_rate: r.replay_half_fps as i32,
            auto_remux: r.auto_remux,
            theme: match self.settings.theme {
                ThemeMode::Dark => 0,
                ThemeMode::Light => 1,
                ThemeMode::System => 2,
            },
            text_size: self.settings.text_size.index() as i32,
            ui_zoom: self.settings.ui_zoom.index() as i32,
            zoom_labels: keep(
                &self.form_models.zoom_labels,
                crate::zoom::labels(self.zoom.area(), self.zoom.os_scale())
                    .into_iter()
                    .map(SharedString::from)
                    .collect(),
            ),
            ffmpeg: format!("FFmpeg libavutil {}", estream_media::version()).into(),
            canvas_names: keep(&self.form_models.canvas_names, canvas_labels.clone()),
            rec_canvas: if r.all_canvases {
                canvas_ids.len() as i32
            } else {
                index_of(r.canvas)
            },
            rec_canvas_names: keep(
                &self.form_models.rec_canvas_names,
                canvas_labels
                    .iter()
                    .cloned()
                    .chain(std::iter::once(SharedString::from("All canvases")))
                    .collect::<Vec<_>>(),
            ),
            dest_canvas: self
                .dest_selected
                .and_then(|i| self.settings.destinations.get(i))
                .map_or(0, |d| index_of(d.stream.canvas)),
            ask_details: self.settings.ask_details,
            share_template: self.settings.share.template.clone().into(),
            share_skip_hidden: self.settings.share.skip_hidden_youtube,
            share_placeholders: crate::share::PLACEHOLDERS.into(),
            backup_names: keep(
                &self.form_models.backup_names,
                backups.iter().map(|b| b.name.as_str().into()).collect(),
            ),
            backup_times: keep(
                &self.form_models.backup_times,
                backups
                    .iter()
                    .map(|b| b.made.format("%b %-d, %-I:%M %p").to_string().into())
                    .collect(),
            ),
            share_webhooks: keep(
                &self.form_models.share_webhooks,
                self.settings
                    .share
                    .webhooks
                    .iter()
                    .map(|w| crate::ui::ShareWebhookRow {
                        name: w.name.clone().into(),
                        go_live: w.on_go_live,
                        mention: w.mention_everyone,
                    })
                    .collect::<Vec<_>>(),
            ),
            share_storage: {
                let note = crate::secret::storage_note();
                let mut chars = note.chars();
                let first = chars.next().map(|c| c.to_lowercase().to_string());
                format!(
                    "Webhook URLs: {}{}",
                    first.unwrap_or_default(),
                    chars.as_str()
                )
                .into()
            },
            game_audio: match self.settings.game_audio {
                GameAudio::Ask => 0,
                GameAudio::Capture => 1,
                GameAudio::Skip => 2,
            },
            chat_emotes: self.settings.chat_emotes,
            scroll_pan: self.settings.scroll_pan,
            chat_third_party: self.settings.chat_third_party,
            chat_animate: self.settings.chat_animate,
            event_sounds: keep(
                &self.form_models.event_sounds,
                crate::livechat::event::StreamEventKind::ALL
                    .iter()
                    .map(|k| crate::ui::EventSoundRow {
                        label: k.label().into(),
                        file: self
                            .settings
                            .event_sounds
                            .get(k)
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                            .into(),
                    })
                    .collect::<Vec<_>>(),
            ),
            event_sound_volume: self.settings.event_sound_volume,
            live_sounds: keep(
                &self.form_models.live_sounds,
                crate::live_sounds::LiveSound::ALL
                    .iter()
                    .map(|s| crate::ui::LiveSoundRow {
                        label: s.label().into(),
                        hint: s.hint().into(),
                        on: self.settings.live_sounds.on(*s),
                    })
                    .collect::<Vec<_>>(),
            ),
            live_sound_volume: self.settings.live_sounds.volume,
            live_sounds_captured: self.desktop_audio_hears_clutch(),
            remote_enabled: self.settings.remote.enabled,
            remote_port: self.settings.remote.port as f32,
            remote_auth: self.settings.remote.auth,
            remote_password: self.settings.remote.password.clone().into(),
            mcp_enabled: self.settings.mcp.enabled,
            mcp_port: self.settings.mcp.port as f32,
            mcp_allow_outputs: self.settings.mcp.allow_outputs,
            vcam_canvas: index_of(self.vcam_canvas()),
            vcam_status: self.vcam_status().1.into(),
            vcam_installed: self.vcam_status().0,
            dest_landscape: self
                .dest_selected
                .and_then(|i| self.settings.destinations.get(i))
                .is_some_and(|d| {
                    d.stream.service.is_portrait() && self.portrait_dests(&[(0, d)]).is_empty()
                }),
            dest_has_portrait: self.portrait_canvas().is_some(),
            account_kind: account.0.into(),
            account_name: account.1.into(),
            account_connecting: account.2,
            account_code: account.3.into(),
            youtube_usage: crate::youtube_quota::summary(
                self.settings
                    .youtube_client
                    .as_ref()
                    .is_some_and(crate::youtube::OwnClient::ready),
            )
            .into(),
            youtube_own: self.settings.youtube_client.is_some(),
            youtube_own_id: self
                .settings
                .youtube_client
                .as_ref()
                .map(|c| c.id.clone())
                .unwrap_or_default()
                .into(),
            youtube_own_secret_set: self
                .settings
                .youtube_client
                .as_ref()
                .is_some_and(|c| !c.secret.is_empty()),
            ..self.update_form(self.performance_form(self.clip_settings_form(stream_form(
                &self.settings.destinations,
                self.dest_selected,
                &self.gpu.gpus,
            ))))
        });
    }

    /// The integrations shown in Settings → Clips, in order.
    const CLIP_INTEGRATIONS: [(estream_clips::Integration, &'static str); 6] = [
        (estream_clips::Integration::Cs2Gsi, "Counter-Strike 2"),
        (estream_clips::Integration::Dota2Gsi, "Dota 2"),
        (
            estream_clips::Integration::LeagueLiveClient,
            "League of Legends",
        ),
        (
            estream_clips::Integration::PubgReplay,
            estream_clips::integrations::replay::pubg::GAME,
        ),
        (
            estream_clips::Integration::FortniteReplay,
            estream_clips::integrations::replay::fortnite::GAME,
        ),
        (
            estream_clips::Integration::RocketLeagueReplay,
            estream_clips::integrations::replay::rocket_league::GAME,
        ),
    ];

    /// Settings → Clips status of a connected game whose events come from its replays.
    fn replay_status(integration: estream_clips::Integration) -> &'static str {
        use estream_clips::Integration as I;
        let saved = estream_clips::integrations::replay::has_replays(integration);
        match (integration, saved) {
            (I::PubgReplay, true) => {
                "Connected · events arrive when a Battle Royale match ends (other modes save no replay)"
            }
            (I::PubgReplay, false) => "Turn on replays in PUBG to get events",
            (I::FortniteReplay, true) => "Connected · events arrive when each match ends",
            (I::FortniteReplay, false) => "Turn on Record Replays in Fortnite to get events",
            (I::RocketLeagueReplay, true) => {
                "Connected · goals and wins arrive when each match ends"
            }
            (I::RocketLeagueReplay, false) => {
                "Turn on Auto Save Replays in Rocket League to get events"
            }
            _ => "Connected",
        }
    }

    /// Settings → Clips fields, on top of `form`.
    fn clip_settings_form(&self, form: SettingsForm) -> SettingsForm {
        use crate::ui::{ClipIntegrationRow, ClipRuleRow};
        use estream_clips::Integration;
        let c = &self.settings.clips;
        let integrations: Vec<ClipIntegrationRow> = Self::CLIP_INTEGRATIONS
            .iter()
            .map(|(integration, name)| {
                let connected = c.connected.contains(integration);
                let status = match (connected, integration) {
                    (false, _) => "Not connected".to_owned(),
                    (true, Integration::LeagueLiveClient) => {
                        "Connected · events arrive while a match is on".to_owned()
                    }
                    (true, i) if i.is_replay() => Self::replay_status(*i).to_owned(),
                    (true, _) => match self.clipper.last_seen(*integration) {
                        Some(t) if t.elapsed() < Duration::from_secs(30) => {
                            "Receiving events".to_owned()
                        }
                        Some(_) => "Connected · no events lately (is the game open?)".to_owned(),
                        None => "Connected · waiting for the game".to_owned(),
                    },
                };
                ClipIntegrationRow {
                    name: (*name).into(),
                    status: status.into(),
                    connected,
                }
            })
            .collect();
        let rule_games: Vec<SharedString> = Self::CLIP_INTEGRATIONS
            .iter()
            .map(|(_, n)| SharedString::from(*n))
            .collect();
        let (integration, game) = Self::CLIP_INTEGRATIONS
            .get(self.clip_rule_game)
            .copied()
            .unwrap_or(Self::CLIP_INTEGRATIONS[0]);
        let rules: Vec<ClipRuleRow> = crate::settings::integration_events(integration)
            .iter()
            .filter_map(|e| c.rules.iter().find(|r| r.game == game && r.event == *e))
            .map(|r| ClipRuleRow {
                event: r.event.label().into(),
                enabled: r.enabled,
                pre: r.pre as f32,
                post: r.post as f32,
            })
            .collect();
        SettingsForm {
            clip_mode: c.mode,
            clip_buffer: c.buffer_seconds as f32,
            clip_hotkey: c.hotkey.clone().into(),
            clip_seconds: c.hotkey_seconds as f32,
            clip_max: c.max_seconds as f32,
            clip_sound: c.sound,
            clip_cap: c.storage_cap_gb,
            clip_folder: c
                .folder(&self.settings.recording)
                .display()
                .to_string()
                .into(),
            clip_integrations: keep(&self.form_models.clip_integrations, integrations),
            clip_rule_games: keep(&self.form_models.clip_rule_games, rule_games),
            clip_rule_game: self.clip_rule_game as i32,
            clip_rules: keep(&self.form_models.clip_rules, rules),
            hype_game: c.hype_game,
            hype_mic: c.hype_mic,
            hype_sensitivity: match c.hype_sensitivity {
                estream_clips::Sensitivity::Low => 0,
                estream_clips::Sensitivity::Medium => 1,
                estream_clips::Sensitivity::High => 2,
            },
            clip_ask: self
                .clip_ask
                .as_ref()
                .map(|(exe, _)| exe.clone())
                .unwrap_or_default()
                .into(),
            ..form
        }
    }

    /// Settings → Clips: one numeric field or button. Returns false if `field` isn't a clips one.
    fn clip_setting(&mut self, field: &str, value: f32) -> bool {
        use estream_clips::Integration;
        use estream_clips::integrations::gsi;
        if field == "clip-folder-browse" {
            let Some(folder) = crate::file_dialog::new()
                .set_title("Clips folder")
                .set_directory(self.settings.clips.folder(&self.settings.recording))
                .pick_folder()
            else {
                return false;
            };
            self.settings.clips.folder = Some(folder);
            return true;
        }
        let i = value.round().max(0.0) as usize;
        let (_, rule_game) = Self::CLIP_INTEGRATIONS
            .get(self.clip_rule_game)
            .copied()
            .unwrap_or(Self::CLIP_INTEGRATIONS[0]);
        let rule_event = |s: &Self, n: usize| {
            Self::CLIP_INTEGRATIONS
                .get(s.clip_rule_game)
                .and_then(|(integration, _)| {
                    crate::settings::integration_events(*integration)
                        .get(n)
                        .copied()
                })
        };
        // "clip-rule-pre:<n>" and "clip-rule-post:<n>" carry the rule index in the key.
        if let Some((key, n)) = field.split_once(':')
            && let Ok(n) = n.parse::<usize>()
        {
            let Some(event) = rule_event(self, n) else {
                return true;
            };
            let c = &mut self.settings.clips;
            if let Some(r) = c
                .rules
                .iter_mut()
                .find(|r| r.game == rule_game && r.event == event)
            {
                match key {
                    "clip-rule-pre" => r.pre = value.clamp(1.0, 120.0) as u32,
                    "clip-rule-post" => r.post = value.clamp(0.0, 60.0) as u32,
                    _ => return false,
                }
            }
            return true;
        }
        let c = &mut self.settings.clips;
        match field {
            "clip-mode" => c.mode = value > 0.5,
            "clip-buffer" => c.buffer_seconds = value.clamp(30.0, 600.0) as u32,
            "clip-seconds" => c.hotkey_seconds = value.clamp(5.0, 600.0) as u32,
            "clip-max" => c.max_seconds = value.clamp(15.0, 300.0) as u32,
            "clip-sound" => c.sound = value > 0.5,
            "clip-cap" => c.storage_cap_gb = value.clamp(1.0, 2000.0),
            "hype-game" => c.hype_game = value > 0.5,
            "hype-mic" => c.hype_mic = value > 0.5,
            "hype-sensitivity" => {
                c.hype_sensitivity = match i {
                    0 => estream_clips::Sensitivity::Low,
                    2 => estream_clips::Sensitivity::High,
                    _ => estream_clips::Sensitivity::Medium,
                }
            }
            "clip-rule-game" => self.clip_rule_game = i.min(Self::CLIP_INTEGRATIONS.len() - 1),
            "clip-rule-enable" => {
                if let Some(event) = rule_event(self, i)
                    && let Some(r) = self
                        .settings
                        .clips
                        .rules
                        .iter_mut()
                        .find(|r| r.game == rule_game && r.event == event)
                {
                    r.enabled = !r.enabled;
                }
            }
            "clip-ask-yes" | "clip-ask-no" => {
                if let Some((exe, title)) = self.clip_ask.take() {
                    if field == "clip-ask-yes" {
                        let name = if title.trim().is_empty() {
                            exe.trim_end_matches(".exe").to_owned()
                        } else {
                            title
                        };
                        c.user_games.push(estream_clips::UserGame { exe, name });
                    } else {
                        c.not_games.push(exe.to_lowercase());
                    }
                }
            }
            "clip-disconnect" => {
                if let Some((integration, _)) = Self::CLIP_INTEGRATIONS.get(i) {
                    c.connected.retain(|x| x != integration);
                }
            }
            "clip-connect" => {
                let Some((integration, name)) = Self::CLIP_INTEGRATIONS.get(i).copied() else {
                    return true;
                };
                let token = match integration {
                    Integration::Cs2Gsi => &mut c.cs2_token,
                    Integration::Dota2Gsi => &mut c.dota2_token,
                    Integration::LeagueLiveClient => {
                        if !c.connected.contains(&integration) {
                            c.connected.push(integration);
                        }
                        self.toast(
                            format!("{name} connected: clips start in your next match"),
                            false,
                        );
                        return true;
                    }
                    Integration::PubgReplay
                    | Integration::FortniteReplay
                    | Integration::RocketLeagueReplay => {
                        if !c.connected.contains(&integration) {
                            c.connected.push(integration);
                        }
                        let what = match integration {
                            Integration::RocketLeagueReplay => "goals and wins are",
                            Integration::FortniteReplay => "eliminations, knocks and wins are",
                            _ => "kills, knocks and wins are",
                        };
                        self.toast(
                            format!(
                                "{name} connected: {what} read from its replay when each match ends"
                            ),
                            false,
                        );
                        return true;
                    }
                };
                if token.is_empty() {
                    *token = gsi::new_token();
                }
                let token = token.clone();
                let port = self.clipper.gsi_port().unwrap_or(c.gsi_port);
                match gsi::install(integration, None, port, &token) {
                    Ok(path) => {
                        let c = &mut self.settings.clips;
                        if !c.connected.contains(&integration) {
                            c.connected.push(integration);
                        }
                        tracing::info!(path = %path.display(), "game state integration installed");
                        self.toast(
                            format!("{name} connected. If the game is open, restart it to start auto-clip."),
                            false,
                        );
                    }
                    Err(e) => self.toast(format!("Couldn't connect {name}: {e}"), true),
                }
            }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------ performance profiles

    /// What the hardware probe found (empty until it finishes).
    fn hardware(&self) -> crate::performance::Hardware {
        self.hardware
            .lock()
            .ok()
            .and_then(|h| h.clone())
            .unwrap_or_default()
    }

    fn hardware_known(&self) -> bool {
        self.hardware.lock().is_ok_and(|h| h.is_some())
    }

    /// The probe usually finished at startup; if not, finishes it now (encoders are cached).
    fn ensure_hardware(&mut self) {
        if !self.hardware_known() {
            let hw = crate::performance::Hardware::probe(
                &self.gpu.info.name,
                self.gpu.info.device_type == estream_gpu::wgpu::DeviceType::IntegratedGpu,
                &self.gpu.gpus,
            );
            if let Ok(mut slot) = self.hardware.lock() {
                *slot = Some(hw);
            }
        }
    }

    /// The size and frame rate of the canvas a destination streams (the first canvas when it
    /// has none, 1080p60 before the engine runs).
    fn stream_canvas(&self, s: &estream_media::StreamSettings) -> (u32, u32, f64) {
        self.engine
            .as_ref()
            .and_then(|e| {
                let snapshot = e.snapshot();
                s.canvas
                    .and_then(|id| snapshot.canvases.iter().find(|c| c.id == id))
                    .or(snapshot.canvases.first())
                    .map(|c| (c.width, c.height, c.fps.as_f64()))
            })
            .unwrap_or((1920, 1080, 60.0))
    }

    /// What each destination needs, for the upload budget: at its own output size and
    /// frame rate, or at `output` (a profile's) when given.
    fn stream_needs(
        &self,
        output: Option<(estream_media::OutputSize, bool)>,
    ) -> Vec<crate::performance::StreamNeed> {
        self.settings
            .destinations
            .iter()
            .map(|d| {
                let (w, h, fps) = self.stream_canvas(&d.stream);
                let (size, half) = output.unwrap_or((d.stream.size, d.stream.half_fps));
                let format = size.format(half, fps);
                let (width, height) = format.size(w, h);
                let fps = if format.step == 2 { fps / 2.0 } else { fps };
                crate::performance::StreamNeed {
                    service: d.stream.service,
                    enabled: d.enabled,
                    current_kbps: d.stream.bitrate_kbps,
                    audio_kbps: d.stream.audio_bitrate_kbps,
                    width,
                    height,
                    fps,
                }
            })
            .collect()
    }

    /// Each destination's recommended bitrate and why. With an upload test, enabled
    /// destinations share the measured upload (up to the platform's ceiling); otherwise, and
    /// for disabled ones, the platform's table value. `None` keeps the bitrate (a custom
    /// server without a test).
    fn bitrate_plan(
        &self,
        output: Option<(estream_media::OutputSize, bool)>,
    ) -> Vec<(Option<u32>, Option<&'static str>)> {
        use crate::performance::Limit;
        let needs = self.stream_needs(output);
        let fits = match self.settings.upload {
            Some(test) => crate::performance::budget(test.kbps, &needs),
            None => vec![None; needs.len()],
        };
        needs
            .iter()
            .zip(fits)
            .map(|(n, fit)| match fit {
                Some(fit) => (
                    Some(fit.kbps),
                    Some(match fit.limit {
                        Limit::Upload => "limited by your upload",
                        Limit::Platform => "the platform's maximum",
                        Limit::Kept => "fits your upload",
                    }),
                ),
                None if n.service == Service::Custom => (None, None),
                None => (
                    Some(n.service.recommended_kbps(n.width, n.height, n.fps)),
                    None,
                ),
            })
            .collect()
    }

    /// When the upload leaves a destination less than its canvas needs for a clear picture:
    /// what to do about it, for the Performance page.
    fn upload_note(&self) -> String {
        let Some(test) = self.settings.upload else {
            return String::new();
        };
        let needs = self.stream_needs(None);
        let fits = crate::performance::budget(test.kbps, &needs);
        let short: Vec<String> = self
            .settings
            .destinations
            .iter()
            .zip(&needs)
            .zip(&fits)
            .filter_map(|((d, n), fit)| {
                let fit = fit.filter(|f| f.short)?;
                let need = n.service.minimum_kbps(n.width, n.height, n.fps);
                Some(format!(
                    "{} gets {:.1} Mb/s, and {}p at {} fps needs about {:.1} Mb/s",
                    d.name,
                    fit.kbps as f64 / 1000.0,
                    n.width.min(n.height),
                    n.fps.round(),
                    need as f64 / 1000.0
                ))
            })
            .collect();
        if short.is_empty() {
            return String::new();
        }
        format!(
            "Your upload is tight: {}. Streaming at 720p or half the frame rate would look \
             sharper (the destination's Size and frame rate, or the Basic profile).",
            short.join("; ")
        )
    }

    /// The settings `profile` would set, from the current ones.
    fn profile_target(&self, profile: crate::performance::Profile) -> crate::performance::Covered {
        let bitrates: Vec<Option<u32>> = self
            .bitrate_plan(Some(profile.output()))
            .into_iter()
            .map(|p| p.0)
            .collect();
        let hw = self.hardware();
        let target =
            crate::performance::Covered::read(&self.settings).with_profile(profile, &hw, &bitrates);
        // A heavier profile than the recommended one is the user's own choice: it stays as it
        // is, and going live warns when it doesn't fit.
        if profile.index() > crate::performance::recommend(&hw).index() {
            return target;
        }
        let mut fitted = self.settings.clone();
        target.write(&mut fitted);
        match self.encode_context().fit(&mut fitted) {
            Some(_) => crate::performance::Covered::read(&fitted),
            None => target,
        }
    }

    /// The profile in use: its own settings, or those fitted to this PC's encoder.
    fn current_profile(&self) -> Option<crate::performance::Profile> {
        let now = crate::performance::Covered::read(&self.settings);
        now.profile(&self.hardware()).or_else(|| {
            crate::performance::Profile::ALL
                .into_iter()
                .find(|p| self.profile_target(*p).same_but_bitrates(&now))
        })
    }

    /// What decides whether this setup's encodes fit the graphics card.
    fn encode_context(&self) -> crate::encode_load::Context {
        let canvases = self.engine.as_ref().map_or_else(Vec::new, |e| {
            e.snapshot()
                .canvases
                .iter()
                .map(|c| crate::encode_load::Canvas {
                    id: c.id,
                    width: c.width,
                    height: c.height,
                    fps: c.fps.as_f64(),
                })
                .collect()
        });
        crate::encode_load::Context {
            canvases,
            speeds: self.encoder_speeds(),
            also: crate::encode_load::Also {
                replay: self.replay.is_some() || self.settings.clips.mode,
                recording: self.recording.is_some(),
            },
            sources: self.source_loads(),
        }
    }

    /// The measured encoder speeds (empty before a test, or after a driver or Clutch update).
    fn encoder_speeds(&self) -> Vec<estream_media::speed::EncoderSpeed> {
        if let Some(sim) = crate::performance::Simulated::from_env() {
            // Until the hardware probe is done, asking for the encoders would wait for it.
            return self
                .hardware_known()
                .then(|| self.hardware_h264().first().and_then(|e| sim.speeds(e)))
                .flatten()
                .unwrap_or_default();
        }
        let key = crate::settings::EncoderProbe::key(&self.gpu.gpus);
        self.settings
            .encoder_speeds
            .as_ref()
            .filter(|s| s.key == key)
            .map(|s| s.speeds.clone())
            .unwrap_or_default()
    }

    /// The hardware H.264 encoders that open here, best first.
    fn hardware_h264(&self) -> Vec<String> {
        estream_media::encode::available(estream_media::VideoCodec::H264)
            .into_iter()
            .filter(|e| e.hardware)
            .map(|e| e.name.to_owned())
            .collect()
    }

    /// Whether a game or an output uses the graphics card: a speed test would make the game
    /// stutter, and measure too little.
    fn encoders_busy(&self) -> bool {
        self.stream.is_some()
            || self.recording_any()
            || self.replay.is_some()
            || self.clipper.current_game().is_some()
    }

    /// Measures the hardware encoders for `purpose`, unless that is done already or they are
    /// in use.
    fn start_speed_test(&mut self, purpose: SpeedFor) {
        if self.speed_test.is_none() {
            if self.encoders_busy() || !self.encoder_speeds().is_empty() {
                return;
            }
            self.ensure_hardware();
            let encoders = self.hardware_h264();
            if encoders.is_empty() || crate::performance::Simulated::from_env().is_some() {
                return;
            }
            self.speed_test = Some(crate::encoder_probe::measure(encoders));
        }
        self.speed_for = Some(purpose);
    }

    /// Picks up the encoder speed test's result and acts on what waits for it.
    fn tick_speed_test(&mut self) {
        let Some(test) = &self.speed_test else { return };
        let result = if self.encoders_busy() {
            Err("a game, stream or recording started".into())
        } else if let Some(result) = test.result() {
            result
        } else {
            return;
        };
        self.speed_test = None;
        match result {
            Ok(speeds) => {
                tracing::info!(?speeds, "encoder speeds measured");
                self.settings.encoder_speeds = Some(crate::settings::EncoderSpeeds {
                    key: crate::settings::EncoderProbe::key(&self.gpu.gpus),
                    speeds,
                });
                self.settings.save(&self.paths.settings());
            }
            Err(e) => tracing::warn!(error = %e, "encoder speeds not measured"),
        }
        match self.speed_for.take() {
            // The upload test may still run: its end finishes Optimize then.
            Some(SpeedFor::Optimize) if self.upload_test.is_none() => self.finish_optimize(),
            Some(SpeedFor::FirstRun(applied))
                if *applied == crate::performance::Covered::read(&self.settings) =>
            {
                let profile = crate::performance::recommend(&self.hardware());
                self.profile_target(profile).write(&mut self.settings);
                self.settings.save(&self.paths.settings());
            }
            _ => {}
        }
        if self.window().is_some_and(|w| w.get_settings_open()) {
            self.refresh_settings_form();
        }
    }

    /// Shows Optimize's recommendation, once neither of its tests runs any more.
    fn finish_optimize(&mut self) {
        if self.speed_test.is_some() {
            self.speed_for = Some(SpeedFor::Optimize);
            return;
        }
        self.ensure_hardware();
        self.perf_pending = Some(crate::performance::recommend(&self.hardware()));
    }

    /// Starts an upload speed test, unless one runs already or the stream is live (the test
    /// would take the stream's upload).
    fn start_upload_test(&mut self, purpose: UploadFor) -> bool {
        if self.stream.is_some() {
            return false;
        }
        match &mut self.upload_test {
            Some((_, running)) => *running = purpose,
            None => self.upload_test = Some((crate::speedtest::Test::start(), purpose)),
        }
        self.upload_error = None;
        self.upload_shown = 0;
        true
    }

    /// Picks up the upload test's result and acts on what started it.
    fn tick_upload_test(&mut self) {
        let Some((test, purpose)) = &self.upload_test else {
            return;
        };
        let purpose = *purpose;
        let Some(result) = test.result() else {
            // Show progress on the Performance page every 10%.
            let progress = test.progress() / 10 * 10;
            if progress != self.upload_shown {
                self.upload_shown = progress;
                if self.window().is_some_and(|w| w.get_settings_open()) {
                    self.refresh_settings_form();
                }
            }
            return;
        };
        self.upload_test = None;
        match result {
            Ok(kbps) => {
                self.settings.upload = Some(crate::settings::UploadTest::now(kbps));
                self.settings.save(&self.paths.settings());
            }
            Err(e) => self.upload_error = Some(e),
        }
        match purpose {
            UploadFor::Optimize => self.finish_optimize(),
            UploadFor::Retest => {}
            UploadFor::GoLive => {
                if let Some(w) = self.window()
                    && w.get_golive_open()
                    && let Some(service) = Self::golive_service(&w)
                {
                    w.set_golive_auto(self.golive_auto_line(service).into());
                }
            }
        }
        if self.window().is_some_and(|w| w.get_settings_open()) {
            self.refresh_settings_form();
        }
    }

    /// For a destination the network can't keep up with (health key `dest:<settings index>`):
    /// its settings index and a video bitrate that fits what got through.
    fn network_fit(&self, key: &str) -> Option<(usize, u32)> {
        let index: usize = key.strip_prefix("dest:")?.parse().ok()?;
        let sent = self
            .monitor
            .destinations()
            .iter()
            .find(|d| d.key == key)?
            .kbps;
        let s = &self.settings.destinations.get(index)?.stream;
        crate::performance::fit_to_sent(sent, s.bitrate_kbps, s.audio_bitrate_kbps)
            .map(|kbps| (index, kbps))
    }

    /// The Performance page's upload line.
    fn upload_line(&self) -> String {
        if let Some((test, _)) = &self.upload_test {
            return format!("Testing your upload… {}%", test.progress());
        }
        if let Some(e) = &self.upload_error {
            return format!(
                "Couldn't test your upload ({e}). Bitrates follow each platform's guidance."
            );
        }
        match self.settings.upload {
            Some(t) => {
                let when = chrono::DateTime::from_timestamp(t.tested_at as i64, 0)
                    .map(|d| {
                        d.with_timezone(&chrono::Local)
                            .format("%-d %b, %-I:%M %p")
                            .to_string()
                    })
                    .unwrap_or_default();
                format!("Upload {:.1} Mb/s · tested {when}", t.kbps / 1000.0)
            }
            None => "Upload not tested yet. Optimize tests it (about 10 seconds).".to_owned(),
        }
    }

    /// Heavier features in this setup that the pending Basic profile offers to
    /// lighten (empty for the other profiles).
    fn perf_suggestions(&self) -> Vec<crate::performance::Suggestion> {
        match (&self.engine, self.perf_pending) {
            (Some(engine), Some(crate::performance::Profile::Basic)) => {
                crate::performance::suggestions(&engine.snapshot().sources)
            }
            _ => Vec::new(),
        }
    }

    /// Makes the suggested changes the user ticked, through the command bus.
    fn apply_perf_suggestions(&mut self) {
        let ticked = std::mem::take(&mut self.perf_ticked);
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let commands: Vec<estream_engine::Command> =
            crate::performance::suggestions(&snapshot.sources)
                .iter()
                .zip(ticked.iter().chain(std::iter::repeat(&false)))
                .filter(|(_, on)| **on)
                .flat_map(|(s, _)| {
                    tracing::info!(change = %s.text(), "Basic suggestion applied");
                    s.commands(&snapshot.sources)
                })
                .collect();
        if !commands.is_empty()
            && let Err(e) = engine.execute(estream_engine::Command::Batch { commands })
        {
            tracing::warn!(error = %e, "couldn't apply the Basic suggestions");
        }
    }

    /// Settings → Performance fields, on top of `form`.
    fn performance_form(&self, form: SettingsForm) -> SettingsForm {
        use crate::performance::{Covered, recommend};
        let hw = self.hardware();
        let known = self.hardware_known();
        let now = Covered::read(&self.settings);
        let names: Vec<String> = self
            .settings
            .destinations
            .iter()
            .map(|d| d.name.clone())
            .collect();
        let target = self.perf_pending.map(|p| self.profile_target(p));
        let notes: Vec<Option<&str>> = self
            .bitrate_plan(self.perf_pending.map(|p| p.output()))
            .into_iter()
            .enumerate()
            .map(|(i, (kbps, note))| {
                let set = target
                    .as_ref()
                    .and_then(|t| t.streams.get(i))
                    .map(|s| s.kbps);
                match (kbps, set) {
                    (Some(planned), Some(set)) if set < planned => {
                        Some("so your graphics card keeps up")
                    }
                    _ => note,
                }
            })
            .collect();
        let (cards, gpu_card, note, warning) = self.gpu_card_fields();
        let mut changes = target
            .as_ref()
            .map(|t| now.changes(t, &names, &notes))
            .unwrap_or_default();
        if let Some(t) = target.as_ref().filter(|_| !changes.is_empty()) {
            let encodes = self.encode_context();
            let mut after = self.settings.clone();
            t.write(&mut after);
            if let (Some(before), Some(after)) =
                (encodes.load(&self.settings), encodes.load(&after))
            {
                changes.insert(0, crate::encode_load::load_line((before, after)));
            }
        }
        let changes: Vec<SharedString> = changes.into_iter().map(SharedString::from).collect();
        let suggestions = self.perf_suggestions();
        let suggest: Vec<SharedString> = suggestions.iter().map(|s| s.text().into()).collect();
        let ticked: Vec<bool> = (0..suggestions.len())
            .map(|i| self.perf_ticked.get(i).copied().unwrap_or(false))
            .collect();
        SettingsForm {
            perf_suggest: ModelRc::new(VecModel::from(suggest)),
            perf_suggest_on: ModelRc::new(VecModel::from(ticked)),
            perf_current: self.current_profile().map_or(-1, |p| p.index() as i32),
            perf_recommended: if known {
                recommend(&hw).index() as i32
            } else {
                -1
            },
            perf_found: if known {
                hw.summary().into()
            } else {
                "Checking this PC…".into()
            },
            perf_warning: hw.warning().unwrap_or_default().into(),
            perf_pending: self.perf_pending.map_or(-1, |p| p.index() as i32),
            perf_changes: ModelRc::new(VecModel::from(changes)),
            perf_can_revert: self.perf_revert.is_some(),
            perf_upload: self.upload_line().into(),
            perf_upload_note: self.upload_note().into(),
            perf_testing: self.upload_test.is_some() || self.speed_for == Some(SpeedFor::Optimize),
            perf_live: self.stream.is_some(),
            gpu_cards: ModelRc::new(VecModel::from(cards)),
            gpu_card,
            gpu_card_note: note.into(),
            gpu_card_warning: warning.into(),
            ..form
        }
    }

    /// The GPUs that can be picked on Settings → Performance (not software rasterizers).
    fn gpu_choices(&self) -> Vec<&estream_gpu::GpuInfo> {
        self.gpu.gpus.iter().filter(|g| !g.software).collect()
    }

    /// Settings → Performance → Graphics card: the choices (Automatic first), the chosen one,
    /// what's in use and why, and a warning when screen capture has to cross GPUs.
    fn gpu_card_fields(&self) -> (Vec<SharedString>, i32, String, String) {
        use estream_gpu::Selection;
        let gpus = self.gpu_choices();
        let card = self.settings.graphics_card.as_ref();
        let mut cards = vec![SharedString::from("Automatic (recommended)")];
        cards.extend(gpus.iter().map(|g| SharedString::from(gpu_name(&g.name))));
        let chosen = card.and_then(|c| gpus.iter().position(|g| c.pick().matches(g)));
        let index = chosen.map_or(0, |i| i as i32 + 1);
        let using = gpu_name(&self.gpu.info.name);
        let note = if card != self.gpu_card_started.as_ref() {
            "Applies when you restart Clutch.".to_owned()
        } else {
            match self.gpu.selection {
                Selection::Automatic(reason) => format!("Using {using}: {}.", reason.text()),
                Selection::Chosen => format!("Using {using}."),
                Selection::Missing(_) => format!(
                    "{} wasn't found, so Clutch is using {using} (Automatic).",
                    card.map_or_else(String::new, |c| gpu_name(&c.name))
                ),
            }
        };
        // The GPU that composites after the next start: the chosen one, else today's.
        let next = chosen.map(|i| gpus[i]).or_else(|| {
            gpus.iter()
                .copied()
                .find(|g| g.name == self.gpu.info.name && g.vendor == self.gpu.info.vendor)
        });
        let screen_elsewhere =
            next.is_some_and(|g| !g.main_display) && gpus.iter().any(|g| g.main_display);
        let warning = if screen_elsewhere {
            "This card doesn't drive your main screen, so screen capture copies each frame \
             over from the card that does."
                .to_owned()
        } else {
            String::new()
        };
        (cards, index, note, warning)
    }

    /// Settings → Updates fields, on top of `form`.
    fn update_form(&self, form: SettingsForm) -> SettingsForm {
        use crate::settings::UpdateMode;
        use crate::update::Phase;
        let s = &self.settings.updates;
        let phase = self
            .update_phase
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        let checked = s.last_check.and_then(|t| {
            chrono::DateTime::from_timestamp(t, 0).map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%-d %b, %-I:%M %p")
                    .to_string()
            })
        });
        let (status, action, progress) = match &phase {
            Phase::Idle | Phase::UpToDate => (
                match (&phase, checked) {
                    (Phase::UpToDate, Some(c)) => format!("You're up to date. Checked {c}."),
                    (_, Some(c)) => format!("Last checked {c}."),
                    _ => "Not checked yet.".to_owned(),
                },
                "",
                -1.0,
            ),
            Phase::Checking => ("Checking…".to_owned(), "", -1.0),
            Phase::Available(r) => (
                format!("Clutch {} is out.", r.version.label()),
                "Install",
                -1.0,
            ),
            Phase::Downloading(r) => {
                let (done, total) = self
                    .update_progress
                    .done
                    .lock()
                    .map(|p| *p)
                    .unwrap_or_default();
                (
                    format!(
                        "Downloading Clutch {}… {} of {} MB",
                        r.version.label(),
                        done / 1_000_000,
                        total / 1_000_000
                    ),
                    "",
                    if total > 0 {
                        done as f32 / total as f32
                    } else {
                        0.0
                    },
                )
            }
            Phase::Ready(r, _) => (
                format!(
                    "Clutch {} is ready. It installs when you close Clutch.",
                    r.version.label()
                ),
                "Restart to update",
                -1.0,
            ),
            Phase::Failed(e) => (format!("Couldn't update: {e}."), "", -1.0),
        };
        SettingsForm {
            upd_mode: match s.mode {
                UpdateMode::Auto => 0,
                UpdateMode::Notify => 1,
                UpdateMode::Off => 2,
            },
            upd_betas: s.include_betas(),
            upd_version: crate::update::current().label().into(),
            upd_status: status.into(),
            upd_action: action.into(),
            upd_progress: progress,
            upd_notes: matches!(
                phase,
                Phase::Available(_) | Phase::Downloading(_) | Phase::Ready(..)
            ),
            ..form
        }
    }

    /// Settings → Updates: one field or button. Returns false if `field` isn't an update one.
    fn update_setting(&mut self, field: &str, value: f32) -> bool {
        use crate::settings::UpdateMode;
        use crate::update::Phase;
        match field {
            "upd-mode" => {
                self.settings.updates.mode = match value.round() as i32 {
                    1 => UpdateMode::Notify,
                    2 => UpdateMode::Off,
                    _ => UpdateMode::Auto,
                };
                // Turning automatic installs on downloads what was already found.
                if self.settings.updates.mode == UpdateMode::Auto {
                    self.update_download();
                }
            }
            "upd-betas" => self.settings.updates.betas = Some(value > 0.5),
            "upd-check" => self.update_check(true),
            // Restart to update when one is downloaded, otherwise Install (download) it.
            "upd-action" if self.update_ready_file().is_some() => self.update_restart(),
            "upd-action" => self.update_download(),
            // Settings → About links.
            "about-tour" => self.tour_start(),
            "about-open" => {
                let url = match value as i32 {
                    0 => crate::services::site_url("/"),
                    1 => crate::services::site_url("/docs/install/"),
                    2 => crate::services::site_url("/changelog/"),
                    3 => crate::services::issues_url(),
                    4 => crate::services::site_url("/privacy/"),
                    _ => crate::services::site_url("/licenses/"),
                };
                if let Err(e) = crate::shell::open_url(&url) {
                    self.toast(format!("Couldn't open your browser: {e}"), true);
                }
            }
            "upd-notes" => {
                let page = match &*self.update_phase.lock().unwrap_or_else(|e| e.into_inner()) {
                    Phase::Available(r) | Phase::Downloading(r) | Phase::Ready(r, _) => {
                        Some(r.page.clone())
                    }
                    _ => None,
                };
                if let Some(page) = page {
                    let _ = crate::shell::open_url(&page);
                }
            }
            _ => return false,
        }
        true
    }

    /// Switches every covered setting to `profile` (keeping the old ones for Revert).
    fn apply_profile(&mut self, profile: crate::performance::Profile) {
        let before = crate::performance::Covered::read(&self.settings);
        let target = self.profile_target(profile);
        if target == before {
            self.toast(
                format!("Already using the {} profile", profile.label()),
                false,
            );
            return;
        }
        target.write(&mut self.settings);
        self.perf_revert = Some(before);
        self.settings.save(&self.paths.settings());
        tracing::info!(profile = profile.label(), "performance profile applied");
        let live = self.recording_any() || !self.stream_dests.is_empty();
        self.toast(
            if live {
                format!(
                    "{} profile set. It applies to the next recording or stream.",
                    profile.label()
                )
            } else {
                format!("{} profile set", profile.label())
            },
            false,
        );
    }

    /// First run: applies the recommended profile without asking (nothing was set up yet).
    fn optimize_quietly(&mut self) {
        self.ensure_hardware();
        let profile = crate::performance::recommend(&self.hardware());
        self.profile_target(profile).write(&mut self.settings);
        self.settings.save(&self.paths.settings());
        tracing::info!(
            profile = profile.label(),
            "first run: performance profile applied"
        );
        let applied = crate::performance::Covered::read(&self.settings);
        self.start_speed_test(SpeedFor::FirstRun(Box::new(applied)));
    }

    /// Settings → Performance: one button. Returns false if `field` isn't a performance one.
    fn performance_setting(&mut self, field: &str, value: f32) -> bool {
        use crate::performance::Profile;
        let i = value.round().max(0.0) as usize;
        match field {
            "perf-pick" => {
                self.perf_pending = Profile::ALL.get(i).copied();
                self.perf_ticked.clear();
            }
            "perf-suggest" => {
                if self.perf_ticked.len() <= i {
                    self.perf_ticked.resize(i + 1, false);
                }
                self.perf_ticked[i] = !self.perf_ticked[i];
            }
            "perf-optimize" => {
                // The upload is tested first (not while live: the stream uses it).
                self.start_speed_test(SpeedFor::Optimize);
                if !self.start_upload_test(UploadFor::Optimize) {
                    self.finish_optimize();
                }
            }
            "perf-retest" => {
                self.start_upload_test(UploadFor::Retest);
            }
            "perf-cancel" => {
                self.perf_pending = None;
                self.perf_ticked.clear();
            }
            "perf-gpu-card" => {
                let card = match i {
                    0 => None,
                    i => self
                        .gpu_choices()
                        .get(i - 1)
                        .map(|g| crate::settings::GraphicsCard::of(g)),
                };
                if card != self.settings.graphics_card {
                    tracing::info!(card = ?card.as_ref().map(|c| &c.name), "graphics card chosen");
                    self.settings.graphics_card = card;
                    self.settings.save(&self.paths.settings());
                }
            }
            "perf-apply" => {
                if self.perf_pending == Some(Profile::Basic) {
                    self.apply_perf_suggestions();
                }
                if let Some(p) = self.perf_pending.take() {
                    self.apply_profile(p);
                }
            }
            "perf-revert" => {
                if let Some(before) = self.perf_revert.take() {
                    before.write(&mut self.settings);
                    self.toast("Previous settings restored".into(), false);
                }
            }
            _ => return false,
        }
        true
    }

    /// The current collection's canvases (ids and names), for output canvas pickers.
    fn canvas_choices(&self) -> (Vec<CanvasId>, Vec<SharedString>) {
        let Some(engine) = &self.engine else {
            return (Vec::new(), Vec::new());
        };
        let snapshot = engine.snapshot();
        snapshot
            .canvases
            .iter()
            .map(|c| {
                (
                    c.id,
                    SharedString::from(format!("{} ({} × {})", c.name, c.width, c.height)),
                )
            })
            .unzip()
    }

    pub fn settings_set(&mut self, field: &str, value: f32) {
        use estream_media::{AudioCodec, Container, Preset, RateControl, VideoCodec, encode};
        if let Some(action) = field.strip_prefix("account-") {
            return self.account_action(action);
        }
        if field == "dest-make-platform" {
            if let Some(d) = self
                .dest_selected
                .and_then(|i| self.settings.destinations.get_mut(i))
                && let Some(service) = Service::from_server(&d.stream.server)
            {
                d.stream.service = service;
                self.settings.save(&self.paths.settings());
            }
            return self.refresh_settings_form();
        }
        // The selected destination streams the setup's vertical canvas, made when it has none.
        if field == "dest-portrait" {
            if self.portrait_canvas().is_none()
                && let Some(i) = PRESETS.iter().position(|p| p.height > p.width)
            {
                self.canvas_add(i as i32);
            }
            if let Some(canvas) = self.portrait_canvas()
                && let Some(d) = self
                    .dest_selected
                    .and_then(|i| self.settings.destinations.get_mut(i))
            {
                d.stream.canvas = Some(canvas);
                self.settings.save(&self.paths.settings());
            }
            return self.refresh_settings_form();
        }
        // A platform that shows streams upright gets the vertical canvas, if there is one and
        // no canvas was chosen.
        if field == "stream-service"
            && let Some(service) = Service::ALL.get(value.round().max(0.0) as usize)
            && service.is_portrait()
            && let Some(canvas) = self.portrait_canvas()
            && let Some(d) = self
                .dest_selected
                .and_then(|i| self.settings.destinations.get_mut(i))
        {
            d.stream.canvas.get_or_insert(canvas);
        }
        if field == "youtube-own" {
            let on = value > 0.5;
            if on != self.settings.youtube_client.is_some() {
                self.settings.youtube_client = on.then(crate::youtube::OwnClient::default);
                self.youtube_client_changed();
            }
            return;
        }
        if ((field.starts_with("clip") || field.starts_with("hype"))
            && self.clip_setting(field, value))
            || (field.starts_with("perf-") && self.performance_setting(field, value))
            // The About page's links are handled with the updates (both open release pages).
            || ((field.starts_with("upd-") || field.starts_with("about-"))
                && self.update_setting(field, value))
        {
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
            return;
        }
        let i = value.round().max(0.0) as usize;
        let (canvas_ids, _) = self.canvas_choices();
        if field == "dest-canvas"
            && let Some(d) = self
                .dest_selected
                .and_then(|i| self.settings.destinations.get_mut(i))
        {
            d.stream.canvas = canvas_ids.get(i).copied();
        }
        // Destination list.
        let live_configs: Vec<usize> = self.stream_dests.iter().map(|d| d.config).collect();
        match field {
            "dest-select" => self.dest_selected = Some(i),
            "dest-add" => {
                let n = self.settings.destinations.len() + 1;
                self.settings
                    .destinations
                    .push(crate::settings::DestinationConfig {
                        name: format!("Destination {n}"),
                        ..Default::default()
                    });
                self.dest_selected = Some(self.settings.destinations.len() - 1);
            }
            "dest-remove" if live_configs.contains(&i) => {
                self.toast(
                    "End the stream before removing a live destination".into(),
                    true,
                );
                return;
            }
            "dest-remove" if i < self.settings.destinations.len() => {
                self.settings.destinations.remove(i);
                // Keep live destinations pointing at the right settings entries.
                for d in &mut self.stream_dests {
                    if d.config > i {
                        d.config -= 1;
                    }
                }
                self.dest_selected = match self.dest_selected {
                    _ if self.settings.destinations.is_empty() => None,
                    Some(s) if s >= i => Some(s.saturating_sub(1)),
                    other => other,
                };
            }
            "dest-enable" => {
                if let Some(d) = self.settings.destinations.get_mut(i) {
                    d.enabled = !d.enabled;
                }
                // The live panel's checkboxes show it too.
                self.update_outputs();
            }
            "dest-youtube-feed" => {
                if let Some(d) = self
                    .dest_selected
                    .and_then(|s| self.settings.destinations.get_mut(s))
                {
                    d.youtube_feed = if i == 1 {
                        crate::settings::YouTubeFeed::Vertical
                    } else {
                        crate::settings::YouTubeFeed::Horizontal
                    };
                }
            }
            "dest-add-vertical" => self.add_vertical_feed(),
            _ => {}
        }
        // Editor fields act on the selected destination.
        let selected = self.dest_selected;
        if let Some(s) = selected
            .and_then(|i| self.settings.destinations.get_mut(i))
            .map(|d| &mut d.stream)
        {
            Self::set_stream_field(s, field, value, i);
        }
        let r = &mut self.settings.recording;
        match field {
            "container" => r.container = Container::ALL.get(i).copied().unwrap_or_default(),
            "codec" => {
                r.codec = VideoCodec::ALL.get(i).copied().unwrap_or_default();
                r.encoder = "auto".into();
            }
            "encoder" => {
                r.encoder = if i == 0 {
                    "auto".into()
                } else {
                    encode::available(r.codec)
                        .get(i - 1)
                        .map_or("auto".into(), |e| e.name.to_owned())
                }
            }
            "rate-control" => {
                r.rate_control = [
                    RateControl::Cbr,
                    RateControl::Vbr,
                    RateControl::ConstantQuality,
                ]
                .get(i)
                .copied()
                .unwrap_or_default()
            }
            "bitrate" => r.bitrate_kbps = value.clamp(500.0, 150_000.0) as u32,
            "quality" => r.quality = value.clamp(1.0, 51.0) as u32,
            "keyframe" => r.keyframe_seconds = value.clamp(1.0, 10.0) as u32,
            "preset" => {
                r.preset = [Preset::Performance, Preset::Balanced, Preset::Quality]
                    .get(i)
                    .copied()
                    .unwrap_or_default()
            }
            "audio-codec" => {
                r.audio_codec = if i == 1 {
                    AudioCodec::Opus
                } else {
                    AudioCodec::Aac
                }
            }
            "audio-bitrate" => r.audio_bitrate_kbps = value.clamp(64.0, 512.0) as u32,
            "tracks" => r.tracks = (value.round() as i32).clamp(1, 63) as u8,
            "replay-seconds" => r.replay_seconds = value.clamp(5.0, 300.0) as u32,
            "rec-size" => r.size = estream_media::OutputSize::from_index(i),
            "rec-rate" => r.half_fps = i == 1,
            "replay-size" => r.replay_size = estream_media::OutputSize::from_index(i),
            "replay-rate" => r.replay_half_fps = i == 1,
            "auto-remux" => r.auto_remux = value > 0.5,
            "source-tracks" => r.source_tracks = value > 0.5,
            "rec-sources-only" => r.sources_only = i == 1,
            "source-size" => r.source_size = estream_media::SourceSize::from_index(i),
            "source-rate" => r.source_half_fps = i == 1,
            "source-full-mix" => r.source_full_mix = value > 0.5,
            "source-background" => {
                r.source_background = SOURCE_BACKGROUNDS[i.min(SOURCE_BACKGROUNDS.len() - 1)]
            }
            "rec-canvas" => {
                let ids = &canvas_ids;
                r.all_canvases = i >= ids.len();
                r.canvas = ids.get(i).copied();
            }
            "ask-details" => self.settings.ask_details = value > 0.5,
            "share-skip-hidden" => self.settings.share.skip_hidden_youtube = value > 0.5,
            "share-webhook-go-live" => {
                if let Some(w) = self.settings.share.webhooks.get_mut(i) {
                    w.on_go_live = !w.on_go_live;
                }
            }
            "share-webhook-mention" => {
                if let Some(w) = self.settings.share.webhooks.get_mut(i) {
                    w.mention_everyone = !w.mention_everyone;
                }
            }
            "share-webhook-remove" if i < self.settings.share.webhooks.len() => {
                self.settings.share.webhooks.remove(i);
            }
            "share-webhook-test" => {
                if let Some(w) = self.settings.share.webhooks.get(i) {
                    let text = match self.announcement() {
                        Some(message) => format!(
                            "Test from Clutch. When you go live, this channel gets:\n\n{message}"
                        ),
                        None => "Test from Clutch. Unlisted and private YouTube streams aren't \
                                 announced, so this channel gets nothing for them."
                            .to_owned(),
                    };
                    self.spawn_post(w, text, false);
                }
                return;
            }
            "game-audio" => {
                self.settings.game_audio = match i {
                    1 => GameAudio::Capture,
                    2 => GameAudio::Skip,
                    _ => GameAudio::Ask,
                };
            }
            "chat-emotes" => self.settings.chat_emotes = value > 0.5,
            "scroll-pan" => {
                self.settings.scroll_pan = value > 0.5;
                if let Some(w) = self.window() {
                    w.set_scroll_pan(self.settings.scroll_pan);
                }
            }
            "chat-third-party" => {
                self.settings.chat_third_party = value > 0.5;
                crate::livechat::emotes::set_third_party(value > 0.5);
            }
            "chat-animate" => self.settings.chat_animate = value > 0.5,
            "event-sound-pick" | "event-sound-play" | "event-sound-clear" => {
                use crate::livechat::event::StreamEventKind;
                let Some(&kind) = StreamEventKind::ALL.get(value.round().max(0.0) as usize) else {
                    return;
                };
                match field {
                    "event-sound-pick" => {
                        let Some(path) = crate::file_dialog::new()
                            .set_title(format!("Sound for {}", kind.label()))
                            .add_filter("Sound", &["wav", "ogg", "mp3", "flac", "m4a"])
                            .pick_file()
                        else {
                            return;
                        };
                        self.missing_sounds.remove(&path);
                        self.settings.event_sounds.insert(kind, path);
                        self.play_event_sound(kind);
                    }
                    "event-sound-play" => self.play_event_sound(kind),
                    _ => {
                        self.settings.event_sounds.remove(&kind);
                    }
                }
            }
            // value: the sound's row, plus 100 to switch it on.
            "live-sound" | "live-sound-play" => {
                let row = value.round().max(0.0) as usize;
                let Some(&sound) = crate::live_sounds::LiveSound::ALL.get(row % 100) else {
                    return;
                };
                if field == "live-sound-play" {
                    self.play_live_sound(sound);
                } else {
                    self.settings.live_sounds.set(sound, row >= 100);
                }
            }
            "live-sound-volume" => self.settings.live_sounds.volume = value.clamp(0.0, 1.0),
            "event-sound-volume" => self.settings.event_sound_volume = value.clamp(0.0, 1.0),
            "remote-enable" => {
                self.settings.remote.enabled = value > 0.5;
                self.remote_restart_at = Some(Instant::now());
            }
            "remote-auth" => {
                self.settings.remote.auth = value > 0.5;
                self.remote_restart_at = Some(Instant::now());
            }
            "remote-port" => {
                self.settings.remote.port = value.clamp(1024.0, 65535.0) as u16;
                self.remote_restart_at = Some(Instant::now() + Duration::from_millis(800));
            }
            "remote-apply" if self.remote_restart_at.is_some() => {
                self.remote_restart_at = Some(Instant::now());
            }
            "mcp-enable" => {
                self.settings.mcp.enabled = value > 0.5;
                self.mcp_restart_at = Some(Instant::now());
            }
            "mcp-port" => {
                self.settings.mcp.port = value.clamp(1024.0, 65535.0) as u16;
                self.mcp_restart_at = Some(Instant::now() + Duration::from_millis(800));
            }
            "mcp-apply" if self.mcp_restart_at.is_some() => {
                self.mcp_restart_at = Some(Instant::now());
            }
            "mcp-allow" => self.settings.mcp.allow_outputs = value > 0.5,
            "mcp-regenerate" => {
                self.settings.mcp.generate_token();
                self.mcp_restart_at = Some(Instant::now());
                self.toast(
                    "New token made. Copy the connection again into your assistants.".into(),
                    false,
                );
            }
            "mcp-copy-http" | "mcp-copy-command" if self.settings.mcp.token.is_empty() => {
                self.toast("Turn on AI assistants first".into(), false);
            }
            "mcp-copy-http" => {
                let text = self.mcp_connection(true);
                self.copy(
                    &text,
                    "Copied. Paste it into your assistant's MCP settings.".into(),
                );
            }
            "mcp-copy-command" => {
                let text = self.mcp_connection(false);
                self.copy(
                    &text,
                    "Copied. Paste it into your assistant's MCP settings.".into(),
                );
            }
            "vcam-canvas" => {
                self.settings.vcam_canvas = canvas_ids.get(i).copied();
                if let (Some(cam), Some(canvas)) = (&self.vcam, self.vcam_canvas()) {
                    cam.set_canvas(canvas);
                }
            }
            "vcam-install" => self.install_vcam(false),
            "remote-generate" => {
                self.settings.remote.generate_password();
                self.remote_restart_at = Some(Instant::now());
            }
            "theme" => {
                self.settings.theme = match i {
                    1 => ThemeMode::Light,
                    2 => ThemeMode::System,
                    _ => ThemeMode::Dark,
                };
                self.apply_theme();
            }
            "text-size" => {
                self.settings.text_size = crate::settings::TextSize::ALL
                    .get(i)
                    .copied()
                    .unwrap_or_default();
                self.apply_theme();
            }
            "ui-zoom" => {
                self.set_zoom(crate::settings::UiZoom::from_index(i));
            }
            _ => {}
        }
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    /// Applies a numeric editor field to a destination's stream settings.
    fn set_stream_field(s: &mut estream_media::StreamSettings, field: &str, value: f32, i: usize) {
        use estream_media::{VideoCodec, encode};
        match field {
            "stream-service" => {
                s.service = Service::ALL.get(i).copied().unwrap_or_default();
                if s.service != Service::Custom {
                    s.server = s.service.default_server().to_owned();
                }
            }
            "stream-codec" => {
                s.codec = VideoCodec::ALL.get(i).copied().unwrap_or_default();
                s.encoder = "auto".into();
            }
            "stream-encoder" => {
                s.encoder = if i == 0 {
                    "auto".into()
                } else {
                    encode::available(s.codec)
                        .get(i - 1)
                        .map_or("auto".into(), |e| e.name.to_owned())
                }
            }
            "stream-bitrate" => s.bitrate_kbps = value.clamp(500.0, 50_000.0) as u32,
            "stream-audio-bitrate" => s.audio_bitrate_kbps = value.clamp(64.0, 320.0) as u32,
            "stream-track" => s.audio_track = i.min(5) as u8,
            "stream-reconnect" => s.reconnect = value > 0.5,
            "stream-size" => s.size = estream_media::OutputSize::from_index(i),
            "stream-rate" => s.half_fps = i == 1,
            _ => {}
        }
    }

    pub fn settings_text(&mut self, field: &str, value: &str) {
        let value = value.trim();
        match field {
            // Kept until Connect; never saved as typed.
            "rumble-link" => {
                self.rumble_link = value.to_owned();
                return;
            }
            "youtube-client-id" | "youtube-client-secret" => {
                if let Some(client) = &mut self.settings.youtube_client {
                    if field == "youtube-client-id" {
                        client.id = value.to_owned();
                    } else {
                        client.set_secret(value);
                    }
                    self.youtube_client_changed();
                }
                return;
            }
            // A link from the settings or the Go live box (the YouTube API Services notice).
            "open-link" => {
                if let Err(e) = crate::shell::open_url(value) {
                    self.toast(format!("Couldn't open your browser: {e}"), true);
                }
                return;
            }
            "backup-save" => {
                match self.backup_settings_now(value) {
                    Ok(b) => {
                        self.toast(format!("Settings backed up as “{}”", b.name), false);
                        if let Some(w) = self.window() {
                            w.set_settings_backup_name(SharedString::new());
                        }
                    }
                    Err(e) => self.toast(e, true),
                }
                self.refresh_settings_form();
                return;
            }
            "backup-restore" => {
                match self.restore_backup(value) {
                    Ok((restored, before)) => self.toast(
                        format!(
                            "Restored “{restored}” (the settings from before are kept as \
                             “{before}”). Audio devices and hotkeys follow it after a restart."
                        ),
                        false,
                    ),
                    Err(e) => self.toast(e, true),
                }
                self.refresh_settings_form();
                return;
            }
            _ => {}
        }
        let selected = self
            .dest_selected
            .and_then(|i| self.settings.destinations.get_mut(i));
        match (field, selected) {
            ("dest-name", Some(d)) if !value.is_empty() => d.name = value.to_owned(),
            ("dest-channel", Some(d)) => d.channel = value.to_owned(),
            ("share-template", _) => {
                self.settings.share.template = value.to_owned();
                // Saved without rebuilding the form, which would interrupt typing.
                self.settings.save(&self.paths.settings());
                return;
            }
            ("stream-server", Some(d)) => d.stream.server = value.to_owned(),
            ("stream-key", Some(d)) => d.set_key(value),
            ("folder", _) if !value.is_empty() => {
                self.settings.recording.folder = PathBuf::from(value)
            }
            ("filename", _) if !value.is_empty() => {
                self.settings.recording.filename = value.to_owned()
            }
            ("clip-hotkey", _) => {
                if value.is_empty() {
                    self.settings.clips.hotkey.clear();
                } else {
                    match estream_project::Chord::parse(value) {
                        Some(chord) => self.settings.clips.hotkey = chord.to_string(),
                        None => {
                            self.toast(
                                format!(
                                    "“{value}” isn't a key combination; try F8 or Ctrl+Shift+C"
                                ),
                                true,
                            );
                            self.refresh_settings_form();
                            return;
                        }
                    }
                }
            }
            ("clip-folder", _) if !value.is_empty() => {
                self.settings.clips.folder = Some(PathBuf::from(value));
            }
            ("remote-password" | "remote-password-draft", _) if !value.is_empty() => {
                self.settings.remote.set_password(value);
                let delay = if field == "remote-password" { 0 } else { 800 };
                self.remote_restart_at = Some(Instant::now() + Duration::from_millis(delay));
            }
            _ => return,
        }
        self.settings.save(&self.paths.settings());
        self.refresh_settings_form();
    }

    pub fn settings_browse(&mut self) {
        if let Some(folder) = crate::file_dialog::new()
            .set_title("Recording folder")
            .set_directory(&self.settings.recording.folder)
            .pick_folder()
        {
            self.settings.recording.folder = folder;
            self.settings.save(&self.paths.settings());
            self.refresh_settings_form();
        }
    }

    // ------------------------------------------------------------ audio

    /// The source being edited: the selected item's source, or a source picked in the mixer.
    fn current_source(&self, snapshot: &Project) -> Option<SourceId> {
        match self.selection {
            Some(sel) => snapshot
                .scenes
                .iter()
                .find_map(|s| s.find_item(sel))
                .and_then(|i| i.source_id()),
            None => self.selected_source,
        }
    }

    fn has_audio(&self, kind: &str) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|e| e.registry().get(kind).is_some_and(|t| t.has_audio()))
    }

    fn audio_inspect(&self, snapshot: &Project) -> AudioInspect {
        let Some(source) = self
            .current_source(snapshot)
            .and_then(|id| snapshot.source(id))
            .filter(|s| self.has_audio(&s.kind))
        else {
            return AudioInspect::default();
        };
        let a = &source.audio;
        let filters: Vec<(FilterRow, Vec<FilterParamRow>)> = a
            .filters
            .iter()
            .map(|f| {
                let kind = estream_engine::audio_engine::filters::kind(&f.kind);
                let params: Vec<FilterParamRow> = kind
                    .map(|k| k.params)
                    .unwrap_or_default()
                    .iter()
                    .map(|p| {
                        let value = f
                            .settings
                            .get(p.key)
                            .and_then(serde_json::Value::as_f64)
                            .map_or(p.default, |v| v as f32);
                        let strong = f.kind == "noise_suppression"
                            && p.key == "strength"
                            && value >= estream_engine::audio_engine::filters::NOISE_STRONG;
                        FilterParamRow {
                            key: p.key.into(),
                            label: p.label.into(),
                            value,
                            minimum: p.min,
                            maximum: p.max,
                            step: p.step,
                            unit: p.unit.into(),
                            percent: false,
                            choices: ModelRc::new(VecModel::from(
                                p.choices.iter().map(|&c| c.into()).collect::<Vec<_>>(),
                            )),
                            has_default: true,
                            default_value: p.default,
                            note: if strong {
                                format!(
                                    "Removes typing and clicks. Delays this sound by {} ms.",
                                    estream_engine::audio_engine::filters::STRONG_DELAY_MS
                                )
                                .into()
                            } else {
                                SharedString::new()
                            },
                        }
                    })
                    .collect();
                let row = FilterRow {
                    id: f.id.clone().into(),
                    name: kind.map_or(f.kind.as_str(), |k| k.name).into(),
                    enabled: f.enabled,
                    params: ModelRc::default(),
                };
                (row, params)
            })
            .collect();
        sync_filter_model(
            &self.audio_filters_model,
            filters,
            |r| &r.id,
            |r| &mut r.params,
        );
        AudioInspect {
            has: true,
            volume_db: a.volume_db,
            muted: a.muted,
            balance: a.balance,
            mono: a.mono,
            sync_ms: a.sync_offset_ms as f32,
            monitoring: match a.monitoring {
                Monitoring::Off => 0,
                Monitoring::MonitorOnly => 1,
                Monitoring::MonitorAndOutput => 2,
            },
            tracks: a.tracks as i32,
            global: a.global,
            filters: ModelRc::from(self.audio_filters_model.clone()),
            problem: if a.monitoring != Monitoring::Off
                && source.kind != "audio_output"
                && desktop_audio_busy_leaving_out()
                && snapshot
                    .sources
                    .iter()
                    .any(|s| s.kind == "audio_output" && !s.audio.muted)
            {
                DOUBLE_AUDIO.into()
            } else {
                SharedString::new()
            },
            name: source.name.clone().into(),
            voice: voice_preset_index(&a.filters),
            input: source.kind == "audio_input",
            talk: match &a.push_to_talk {
                None => 0,
                Some(p) if p.mode == estream_project::TalkMode::Talk => 1,
                Some(_) => 2,
            },
            talk_key: a
                .push_to_talk
                .as_ref()
                .map(|p| p.key.clone())
                .unwrap_or_default()
                .into(),
            talk_release_ms: a
                .push_to_talk
                .as_ref()
                .map_or(estream_project::PushToTalk::default().release_ms, |p| {
                    p.release_ms
                }) as f32,
            talk_conflict: a
                .push_to_talk
                .as_ref()
                .map(|p| talk_key_conflict(snapshot, &self.settings.clips.hotkey, &p.key))
                .unwrap_or_default()
                .into(),
        }
    }

    /// A key went down or up in the window. Windows reads push to talk keys system-wide, so
    /// this only matters elsewhere, where they work while Clutch is in front.
    pub fn talk_key_event(&self, text: &str, down: bool) {
        if cfg!(windows) || self.talk_watched.is_empty() {
            return;
        }
        if let Some(key) = estream_automation::hotkeys::key_name_from_slint(text) {
            self.talk_keys.app_key(&key, down);
        }
    }

    /// Sets the push to talk key of the selected source from a key press in its settings.
    pub fn audio_talk_key(&mut self, text: &str) {
        let Some(key) = estream_automation::hotkeys::key_name_from_slint(text) else {
            self.toast("That key can't be used for push to talk".into(), false);
            return;
        };
        self.update_current_audio(|a| {
            a.push_to_talk.get_or_insert_with(Default::default).key = key;
        });
    }

    /// Applies `change` to a source's mixer settings (one undoable command).
    fn update_audio(&mut self, source: SourceId, change: impl FnOnce(&mut AudioConfig)) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(def) = snapshot.source(source) else {
            return;
        };
        let mut audio = def.audio.clone();
        change(&mut audio);
        if audio != def.audio {
            self.exec(Command::UpdateSourceAudio { source, audio });
        }
    }

    fn update_current_audio(&mut self, change: impl FnOnce(&mut AudioConfig)) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        if let Some(source) = self.current_source(&snapshot) {
            self.update_audio(source, change);
        }
    }

    pub fn audio_set(&mut self, field: &str, value: f32) {
        self.update_current_audio(|a| match field {
            "volume" => a.volume_db = value.clamp(-100.0, 26.0),
            "muted" => a.muted = value > 0.5,
            "balance" => a.balance = value.clamp(0.0, 1.0),
            "mono" => a.mono = value > 0.5,
            "global" => a.global = value > 0.5,
            "sync" => a.sync_offset_ms = value.clamp(0.0, 2000.0).round() as u32,
            "tracks" => a.tracks = (value.round() as i32).clamp(0, 63) as u8,
            "voice" => set_voice_preset(&mut a.filters, value.round() as usize),
            // Off keeps nothing; switching modes keeps the key and the delay.
            "talk" => match value.round() as i32 {
                1 | 2 => {
                    a.push_to_talk.get_or_insert_with(Default::default).mode =
                        if value.round() == 1.0 {
                            estream_project::TalkMode::Talk
                        } else {
                            estream_project::TalkMode::Mute
                        }
                }
                _ => a.push_to_talk = None,
            },
            // The source's levels back to their defaults (mute, filters and routing stay).
            "reset" => reset_levels(a),
            "talk-release" => {
                if let Some(p) = &mut a.push_to_talk {
                    p.release_ms = value.clamp(0.0, 1000.0).round() as u32;
                }
            }
            "monitoring" => {
                a.monitoring = match value.round() as i32 {
                    1 => Monitoring::MonitorOnly,
                    2 => Monitoring::MonitorAndOutput,
                    _ => Monitoring::Off,
                }
            }
            _ => {}
        });
    }

    pub fn filter_add(&mut self, index: i32) {
        let Some(kind) = estream_engine::audio_engine::filters::KINDS.get(index.max(0) as usize)
        else {
            return;
        };
        self.update_current_audio(|a| {
            a.filters.push(AudioFilterDef {
                id: uuid::Uuid::now_v7().to_string(),
                kind: kind.kind.into(),
                enabled: true,
                settings: serde_json::json!({}),
            });
        });
    }

    pub fn filter_remove(&mut self, id: &str) {
        self.update_current_audio(|a| a.filters.retain(|f| f.id != id));
    }

    pub fn filter_toggle(&mut self, id: &str, enabled: bool) {
        self.update_current_audio(|a| {
            if let Some(f) = a.filters.iter_mut().find(|f| f.id == id) {
                f.enabled = enabled;
            }
        });
    }

    pub fn filter_param(&mut self, id: &str, key: &str, value: f32) {
        self.update_current_audio(|a| {
            if let Some(f) = a.filters.iter_mut().find(|f| f.id == id) {
                if !f.settings.is_object() {
                    f.settings = serde_json::json!({});
                }
                f.settings[key] = serde_json::Value::from(value as f64);
            }
        });
    }

    /// Every setting of one audio filter back to its default (one undo step).
    pub fn filter_reset(&mut self, id: &str) {
        self.update_current_audio(|a| {
            if let Some(f) = a.filters.iter_mut().find(|f| f.id == id) {
                reset_filter(f);
            }
        });
    }

    /// Every volume in the mixer back to 0 dB, as one undo step (the UI asks first).
    pub fn mixer_reset(&mut self) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let commands: Vec<Command> = (0..self.mixer_model.row_count())
            .filter_map(|i| self.mixer_model.row_data(i))
            .filter_map(|s| parse_id(&s.id).map(SourceId))
            .filter_map(|id| snapshot.source(id))
            .filter(|s| s.audio.volume_db != 0.0)
            .map(|s| Command::UpdateSourceAudio {
                source: s.id,
                audio: AudioConfig {
                    volume_db: 0.0,
                    ..s.audio.clone()
                },
            })
            .collect();
        if !commands.is_empty() {
            self.exec(Command::Batch { commands });
        }
    }

    pub fn filter_move(&mut self, id: &str, up: bool) {
        self.update_current_audio(|a| {
            if let Some(i) = a.filters.iter().position(|f| f.id == id) {
                let j = if up {
                    i.checked_sub(1)
                } else {
                    (i + 1 < a.filters.len()).then_some(i + 1)
                };
                if let Some(j) = j {
                    a.filters.swap(i, j);
                }
            }
        });
    }

    // ------------------------------------------------------------ media controls

    /// The player of the selected media or music source, if any.
    fn selected_player(&self) -> Option<Arc<estream_media::player::Player>> {
        let snapshot = self.engine.as_ref()?.snapshot();
        let source = self
            .current_source(&snapshot)
            .and_then(|id| snapshot.source(id))
            .filter(|s| s.kind == "media" || s.kind == "music")?;
        estream_media::player::get(&source.id.to_string())
    }

    /// The controller of the selected music source, if any.
    fn selected_music(&self) -> Option<Arc<estream_media::music_source::Controller>> {
        let snapshot = self.engine.as_ref()?.snapshot();
        let source = self
            .current_source(&snapshot)
            .and_then(|id| snapshot.source(id))
            .filter(|s| s.kind == "music")?;
        estream_media::music_source::get(&source.id.to_string())
    }

    fn media_inspect(&self) -> MediaInspect {
        use estream_media::player::PlayState;
        let Some(player) = self.selected_player() else {
            return MediaInspect::default();
        };
        let s = player.status();
        // Music shows the track's credit (title, artist, license) instead of a file name.
        if let Some(music) = self.selected_music() {
            let (tracks, _, current) = music.window(MUSIC_PLAYED, MUSIC_LIST);
            let tracks: Vec<SharedString> = tracks.into_iter().map(SharedString::from).collect();
            if self.music_tracks.iter().ne(tracks.iter().cloned()) {
                self.music_tracks.set_vec(tracks);
            }
            return MediaInspect {
                has: true,
                item: music.now_playing().into(),
                index: "".into(),
                tracks: ModelRc::from(self.music_tracks.clone()),
                track: current.map_or(-1, |c| c as i32),
                music: true,
                repeat: music.repeat(),
                ..self.media_times(&s)
            };
        }
        let times = self.media_times(&s);
        MediaInspect {
            has: true,
            item: match (&s.state, s.item.is_empty()) {
                (PlayState::Idle, _) | (_, true) => s
                    .error
                    .clone()
                    .unwrap_or_else(|| "Choose a file".into())
                    .into(),
                _ => s.item.clone().into(),
            },
            index: if s.count > 1 {
                format!("{} / {}", s.index + 1, s.count).into()
            } else {
                "".into()
            },
            ..times
        }
    }

    /// Position, progress and play state of a player.
    fn media_times(&self, s: &estream_media::player::PlayerStatus) -> MediaInspect {
        use estream_media::player::PlayState;
        let clock = |d: Duration| {
            let secs = d.as_secs();
            if secs >= 3600 {
                format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
            } else {
                format!("{}:{:02}", secs / 60, secs % 60)
            }
        };
        let time = match s.duration {
            Some(d) => format!("{} / {}", clock(s.position), clock(d)),
            None => clock(s.position),
        };
        MediaInspect {
            time: time.into(),
            progress: s.duration.map_or(0.0, |d| {
                (s.position.as_secs_f32() / d.as_secs_f32().max(0.001)).clamp(0.0, 1.0)
            }),
            paused: s.state == PlayState::Paused,
            ended: s.state == PlayState::Ended,
            ..Default::default()
        }
    }

    pub fn media_control(&mut self, command: &str) {
        let Some(player) = self.selected_player() else {
            return;
        };
        // Music has its own playlist: previous, next and picking a track go to it.
        if let Some(music) = self.selected_music() {
            match command {
                "next" => return music.skip(),
                "previous" => return music.previous(),
                "repeat" => return music.toggle_repeat(),
                _ => {}
            }
            if let Some(n) = command
                .strip_prefix("track:")
                .and_then(|n| n.parse::<usize>().ok())
            {
                let (_, start, _) = music.window(MUSIC_PLAYED, MUSIC_LIST);
                return music.play(start + n);
            }
        }
        match command {
            "toggle" => player.toggle_pause(),
            "restart" => {
                player.set_paused(false);
                player.restart();
            }
            "next" => player.next(),
            "previous" => player.previous(),
            _ => {}
        }
    }

    pub fn media_seek(&mut self, fraction: f32) {
        if let Some(player) = self.selected_player()
            && let Some(duration) = player.status().duration
        {
            player.seek(duration.mul_f32(fraction.clamp(0.0, 1.0)));
        }
    }

    // ------------------------------------------------------------ stats and health

    /// Once a second: gather counters, update health, announce new alerts.
    fn sample_health(&mut self) {
        use estream_health::{CanvasCounters, DestCounters, OutputCounters, Sample};
        use std::sync::atomic::Ordering::Relaxed;
        // A finished encoder probe is kept, so later starts skip it.
        if let Some(probe) = self.encoder_probe.lock().ok().and_then(|mut p| p.take()) {
            self.settings.encoder_probe = Some(probe);
            self.settings.save(&self.paths.settings());
        }
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        self.system
            .watch_disk(Some(self.settings.recording.folder.clone()));
        let canvases = snapshot
            .canvases
            .iter()
            .filter_map(|c| {
                let out = engine.canvas_output(c.id)?;
                Some(CanvasCounters {
                    name: c.name.clone(),
                    target_fps: c.fps.as_f64(),
                    rendered: out.stats.rendered.load(Relaxed),
                    lagged: out.stats.lagged.load(Relaxed),
                    encoder_dropped: out.stats.encoder_dropped.load(Relaxed),
                    render_ms: render_ms(engine, &out),
                })
            })
            .collect();
        let encoder_name = |s: &estream_media::OutputStats| {
            s.encoder.lock().map(|e| e.clone()).unwrap_or_default()
        };
        let hardware =
            |s: &estream_media::OutputStats| estream_media::encode::is_hardware(&encoder_name(s));
        let mut outputs = Vec::new();
        // Sources have counters of their own below.
        if let Some(s) = self.recording.as_ref().and_then(|r| r.canvas_stats()) {
            outputs.push(OutputCounters {
                key: "record".into(),
                name: "Recording".into(),
                encoder: encoder_name(s),
                hardware: hardware(s),
                frames: s.frames.load(Relaxed),
                dropped: s.dropped.load(Relaxed),
                bytes: s.bytes.load(Relaxed),
                audio_gap_ms: s.audio_gap_ms.load(Relaxed),
                recording: true,
            });
        }
        for rec in self.recorded_sources() {
            let s = rec.stats();
            outputs.push(OutputCounters {
                key: format!("source:{}", rec.source),
                name: format!("“{}” recording", rec.name),
                encoder: encoder_name(s),
                hardware: hardware(s),
                frames: s.frames.load(Relaxed),
                dropped: s.dropped.load(Relaxed),
                bytes: s.bytes.load(Relaxed),
                audio_gap_ms: s.audio_gap_ms.load(Relaxed),
                recording: true,
            });
        }
        if let Some(replay) = &self.replay {
            let s = replay.stats();
            outputs.push(OutputCounters {
                key: "replay".into(),
                name: "Replay buffer".into(),
                encoder: encoder_name(s),
                hardware: hardware(s),
                frames: s.frames.load(Relaxed),
                dropped: s.dropped.load(Relaxed),
                bytes: s.bytes.load(Relaxed),
                audio_gap_ms: s.audio_gap_ms.load(Relaxed),
                recording: false,
            });
        }
        let mut destinations = Vec::new();
        if let Some(stream) = &self.stream {
            let encoders = stream.encoders();
            let n = encoders.len();
            for (i, s) in encoders.into_iter().enumerate() {
                outputs.push(OutputCounters {
                    key: format!("stream:{i}"),
                    name: if n > 1 {
                        format!("Stream encoder {}", i + 1)
                    } else {
                        "Stream".into()
                    },
                    encoder: encoder_name(s),
                    hardware: hardware(s),
                    frames: s.frames.load(Relaxed),
                    dropped: s.dropped.load(Relaxed),
                    bytes: s.bytes.load(Relaxed),
                    audio_gap_ms: s.audio_gap_ms.load(Relaxed),
                    recording: false,
                });
            }
            let fps = snapshot.canvases.first().map_or(60.0, |c| c.fps.as_f64());
            for (k, d) in stream.destinations().iter().enumerate() {
                let state = d.state();
                if state == estream_media::StreamState::Stopped {
                    continue;
                }
                let key = self.stream_dests.get(k).map_or(k, |l| l.config).to_string();
                destinations.push(DestCounters {
                    key: format!("dest:{key}"),
                    name: d.name().to_owned(),
                    state: format!("{state:?}"),
                    reconnecting: state == estream_media::StreamState::Reconnecting,
                    bytes: d.stats.bytes.load(Relaxed),
                    dropped: d.stats.network.dropped.load(Relaxed),
                    queue_ms: d.stats.network.queue_ms.load(Relaxed),
                    reconnects: d.stats.network.reconnects.load(Relaxed) as u64,
                    fps,
                });
            }
        }
        let raised = self.monitor.push(Sample {
            at: Instant::now(),
            canvases,
            outputs,
            destinations,
            system: self.system.latest(),
        });
        for alert in raised {
            tracing::warn!(id = %alert.id, detail = %alert.detail, "health alert");
            let problem = alert.severity == estream_health::Severity::Problem;
            let text = format!("{} — {}", alert.title, alert.advice);
            // The encoder or the renderer can't keep up during a game: offer a lighter profile.
            let costly = alert.id.starts_with("encoder:") || alert.id.starts_with("render-lag:");
            let lighter = if costly && self.clipper.current_game().is_some() {
                match self.current_profile() {
                    Some(p) => p.lighter(),
                    None => Some(crate::performance::Profile::Gaming),
                }
            } else {
                None
            };
            // The network can't keep up: offer the bitrate that got through.
            let lower = alert
                .id
                .strip_prefix("network:")
                .and_then(|key| self.network_fit(key));
            match (lighter, lower) {
                (Some(p), _) => self.toast_with_action(
                    text,
                    problem,
                    "Use a lighter profile",
                    ToastAction::Profile(p),
                ),
                (None, Some((i, kbps))) => self.toast_with_action(
                    text,
                    problem,
                    &format!("Use {kbps} kbps"),
                    ToastAction::SetBitrate(i, kbps),
                ),
                (None, None) => self.toast(text, problem),
            }
        }
        self.update_tick();
        // The hardware probe finishes in the background; show its findings once it does.
        if !self.hardware_shown && self.hardware_known() {
            self.hardware_shown = true;
            if self.window().is_some_and(|w| w.get_settings_open()) {
                self.refresh_settings_form();
            }
        }
        let Some(w) = self.window() else { return };
        let mut titles: Vec<String> = self.monitor.alerts().into_iter().map(|a| a.title).collect();
        // A source viewers should see that has gone missing is a warning too.
        let missing = self.program_problems();
        titles.extend(
            missing
                .iter()
                .map(|(_, name, _)| format!("{name} is unavailable")),
        );
        let health = match self.monitor.health() {
            estream_health::Severity::Ok => 0,
            estream_health::Severity::Warning => 1,
            estream_health::Severity::Problem => 2,
        };
        w.set_health(if missing.is_empty() {
            health
        } else {
            health.max(1)
        });
        w.set_health_text(match titles.as_slice() {
            [] => "Healthy".into(),
            [one] => one.clone().into(),
            [first, rest @ ..] => format!("{first} (+{} more)", rest.len()).into(),
        });
        let (id, name) = missing
            .first()
            .map(|(id, name, _)| (id.clone(), name.clone()))
            .unwrap_or_default();
        w.set_source_problem_id(id.into());
        w.set_source_problem(if name.is_empty() {
            SharedString::new()
        } else {
            format!("{name} unavailable").into()
        });
        w.set_source_problem_more(missing.len().saturating_sub(1) as i32);
        w.set_preview_notice(preview_notice(&missing).into());
        if w.get_stats_open() {
            self.refresh_stats();
        }
    }

    /// Visible items of the edited canvas's program scene whose source is unavailable:
    /// (item id, source name, reason).
    fn program_problems(&self) -> Vec<(String, String, String)> {
        let infos = self.engine.as_ref().map(|e| e.source_infos());
        self.program_items(&|_, id| status_problem(infos.as_ref().and_then(|i| i.get(&id))))
    }

    /// The program scene's visible cameras that are turned off. Not a problem while working, but
    /// worth a look before going live.
    fn program_cameras_off(&self) -> Vec<(String, String, String)> {
        self.program_items(&|p, id| {
            let source = p.source(id);
            match source.is_some_and(|s| crate::camera::turned_off(p, s)) {
                true => "Camera is off".into(),
                false => String::new(),
            }
        })
    }

    /// The program scene's visible items for which `reason` has something to say (item id, name,
    /// reason).
    fn program_items(
        &self,
        reason: &dyn Fn(&Project, SourceId) -> String,
    ) -> Vec<(String, String, String)> {
        let Some(engine) = &self.engine else {
            return Vec::new();
        };
        let snapshot = engine.snapshot();
        let Some(scene) = self
            .canvas_of(&snapshot)
            .and_then(|c| c.active_scene)
            .and_then(|id| snapshot.scene(id))
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        unavailable_items(
            &scene.items,
            &snapshot,
            &|id| reason(&snapshot, id),
            &mut out,
        );
        out
    }

    fn open_stats(&mut self) {
        self.refresh_stats();
        if let Some(w) = self.window() {
            w.set_stats_open(true);
        }
    }

    fn refresh_stats(&self) {
        use crate::ui::{AlertRow, StatRow, StatTile, StatsForm};
        let Some(w) = self.window() else { return };
        let m = &self.monitor;
        let history = m.history();
        let p = m.latest();
        /// Sparkline commands for a series in a 100×30 box (0 at the bottom).
        fn spark(values: &[f64], max: f64) -> SharedString {
            if values.len() < 2 {
                return SharedString::new();
            }
            let max = values.iter().copied().fold(max, f64::max).max(1e-9);
            let n = values.len() - 1;
            let mut path = String::new();
            for (i, v) in values.iter().enumerate() {
                let x = i as f64 / n as f64 * 100.0;
                let y = 11.5 - (v / max).clamp(0.0, 1.0) * 11.0;
                path.push_str(&format!(
                    "{}{x:.2} {y:.2} ",
                    if i == 0 { "M " } else { "L " }
                ));
            }
            path.into()
        }
        let series =
            |f: fn(&estream_health::Point) -> f64| -> Vec<f64> { history.iter().map(f).collect() };
        let level = |warn: bool, problem: bool| {
            if problem {
                2
            } else if warn {
                1
            } else {
                0
            }
        };
        let fps_skipped = series(|p| p.skipped_pct);
        let recent_skipped = fps_skipped.iter().rev().take(10).sum::<f64>() / 10.0;
        let gpu = series(|p| p.gpu.unwrap_or(0.0));
        let tiles = vec![
            StatTile {
                label: "FRAME RATE".into(),
                value: format!("{:.1} fps", p.fps).into(),
                sub: format!("target {:.0} · render {:.1} ms", p.target_fps, p.render_ms).into(),
                path: spark(&series(|p| p.fps), p.target_fps),
                level: level(recent_skipped > 2.0, recent_skipped > 10.0),
            },
            StatTile {
                label: "SKIPPED FRAMES".into(),
                value: format!("{recent_skipped:.1}%").into(),
                sub: "average over the last 10 s".into(),
                path: spark(&fps_skipped, 5.0),
                level: level(recent_skipped > 2.0, recent_skipped > 10.0),
            },
            StatTile {
                label: "CPU".into(),
                value: format!("{:.0}%", p.cpu).into(),
                sub: format!("Clutch {:.0}%", p.cpu_process).into(),
                path: spark(&series(|p| p.cpu), 100.0),
                level: level(p.cpu > 90.0, false),
            },
            StatTile {
                label: "GPU".into(),
                value: p.gpu.map_or("—".into(), |g| format!("{g:.0}%")).into(),
                sub: "3D load (busiest GPU)".into(),
                path: if p.gpu.is_some() {
                    spark(&gpu, 100.0)
                } else {
                    SharedString::new()
                },
                level: level(p.gpu.is_some_and(|g| g > 95.0), false),
            },
            StatTile {
                label: "MEMORY".into(),
                value: format!("{:.0} MB", p.memory_mb).into(),
                sub: "used by Clutch".into(),
                path: spark(&series(|p| p.memory_mb), 1.0),
                level: 0,
            },
            StatTile {
                label: "RECORDING DRIVE".into(),
                value: p
                    .disk_free_gb
                    .map_or("—".into(), |g| format!("{g:.0} GB free"))
                    .into(),
                sub: self
                    .settings
                    .recording
                    .folder
                    .ancestors()
                    .last()
                    .map(|r| r.display().to_string())
                    .unwrap_or_default()
                    .into(),
                path: SharedString::new(),
                level: level(
                    p.disk_free_gb.is_some_and(|g| g < 5.0),
                    p.disk_free_gb.is_some_and(|g| g < 1.0),
                ),
            },
            StatTile {
                label: "UPLOAD".into(),
                value: format!("{:.1} Mb/s", p.upload_kbps / 1000.0).into(),
                sub: format!("send delay {:.1} s", p.queue_ms / 1000.0).into(),
                path: spark(&series(|p| p.upload_kbps), 1.0),
                level: level(p.network_dropped_pct > 1.0 || p.queue_ms > 2000.0, false),
            },
            StatTile {
                label: "ENCODER DROPS".into(),
                value: format!("{:.1}%", p.encoder_dropped_pct).into(),
                sub: match estream_media::encoder_sessions() {
                    0 => "worst encoder, last 10 s".into(),
                    1 => "worst encoder, last 10 s · 1 encoder running".into(),
                    n => format!("worst encoder, last 10 s · {n} encoders running").into(),
                },
                path: spark(&series(|p| p.encoder_dropped_pct), 5.0),
                level: level(p.encoder_dropped_pct > 1.0, p.encoder_dropped_pct > 5.0),
            },
        ];
        let encoders: Vec<StatRow> = m
            .outputs()
            .iter()
            .map(|o| StatRow {
                name: o.name.clone().into(),
                detail: o.encoder.clone().into(),
                c1: format!("{:.1}", o.fps).into(),
                c2: format!("{:.1}%", o.dropped_pct).into(),
                c3: format!("{:.1} Mb/s", o.kbps / 1000.0).into(),
                c4: if o.audio_gap_ms == 0 {
                    "None".into()
                } else {
                    format!("{:.1} s", o.audio_gap_ms as f64 / 1000.0).into()
                },
                level: level(
                    o.dropped_pct > 1.0 || o.audio_gap_ms > 0,
                    o.dropped_pct > 5.0,
                ),
            })
            .collect();
        let destinations: Vec<StatRow> = m
            .destinations()
            .iter()
            .map(|d| StatRow {
                name: d.name.clone().into(),
                detail: d.state.clone().into(),
                c1: format!("{:.1} Mb/s", d.kbps / 1000.0).into(),
                c2: format!("{:.1}%", d.dropped_pct).into(),
                c3: format!("{:.1} s", d.queue_ms as f64 / 1000.0).into(),
                c4: d.reconnects.to_string().into(),
                level: level(
                    d.dropped_pct > 0.5 || d.queue_ms > 1000,
                    d.dropped_pct > 1.0 || d.state == "Reconnecting",
                ),
            })
            .collect();
        let alerts: Vec<AlertRow> = m
            .alerts()
            .into_iter()
            .map(|a| AlertRow {
                severity: if a.severity == estream_health::Severity::Problem {
                    2
                } else {
                    1
                },
                title: a.title.into(),
                detail: a.detail.into(),
                advice: a.advice.into(),
            })
            .chain(
                self.program_problems()
                    .into_iter()
                    .map(|(_, name, reason)| AlertRow {
                        severity: 1,
                        title: format!("{name} is unavailable").into(),
                        detail: reason.into(),
                        advice: "Viewers see what's behind it until it's back. Click Edit \
                                 layout, then select it under Sources to fix it, or hide it \
                                 with the eye icon."
                            .into(),
                    }),
            )
            .collect();
        // CPU time per video-thread stage; share of the whole frame in c3.
        let stages: Vec<StatRow> = self
            .engine
            .as_ref()
            .and_then(|e| e.video_timings())
            .filter(|t| t.frames > 0)
            .map(|t| {
                let total = t.total.avg.as_secs_f64().max(1e-9);
                let row = |name: &str, s: &estream_engine::StageTiming, share: bool| StatRow {
                    name: name.into(),
                    detail: SharedString::new(),
                    c1: format!("{:.2} ms", s.avg.as_secs_f64() * 1e3).into(),
                    c2: format!("{:.2} ms", s.p95.as_secs_f64() * 1e3).into(),
                    c3: if share {
                        format!("{:.0}%", s.avg.as_secs_f64() / total * 100.0).into()
                    } else {
                        SharedString::new()
                    },
                    c4: SharedString::new(),
                    level: 0,
                };
                t.stages
                    .iter()
                    .map(|(stage, s)| row(stage.label(), s, true))
                    .chain(std::iter::once(row("Whole frame", &t.total, false)))
                    .collect()
            })
            .unwrap_or_default();
        w.set_stats_form(StatsForm {
            tiles: ModelRc::new(VecModel::from(tiles)),
            encoders: ModelRc::new(VecModel::from(encoders)),
            destinations: ModelRc::new(VecModel::from(destinations)),
            alerts: ModelRc::new(VecModel::from(alerts)),
            stages: ModelRc::new(VecModel::from(stages)),
        });
    }

    // ------------------------------------------------------------ automation

    fn tick_automation(&mut self) {
        if let Some(mut runner) = self.runner.take() {
            runner.tick(self, Instant::now());
            self.runner = Some(runner);
        }
    }

    /// Opens the Automation page in place of whichever page is open.
    /// The Live deck's "Set game hotkeys…": a switch macro for each scene of the edited canvas
    /// that has none, each with a hotkey to fill in, then Automation on the first of them.
    fn scene_hotkey_macros(&mut self) {
        use estream_project::{Chord, Macro, Step, Trigger};
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let Some(canvas) = self.canvas_of(&snapshot).map(|c| c.id) else {
            return;
        };
        let scenes: Vec<(SceneId, String)> = snapshot
            .scenes_of(canvas)
            .map(|s| (s.id, s.name.clone()))
            .collect();
        let mut first = None;
        self.change_automation(|auto, _| {
            for (scene, name) in &scenes {
                if let Some(m) = auto
                    .macros
                    .iter()
                    .find(|m| switch_macro_scene(m) == Some(*scene))
                {
                    first.get_or_insert(m.id);
                    continue;
                }
                let mut m = Macro::new(unique_name(
                    &format!("Switch to {name}"),
                    auto.macros.iter().map(|m| m.name.as_str()),
                ));
                // Scenes belong to this setup.
                m.setup_only = true;
                m.triggers.push(Trigger::Hotkey {
                    chord: Chord::default(),
                });
                m.steps.push(Step::SwitchScene {
                    scene: *scene,
                    cut: false,
                });
                first.get_or_insert(m.id);
                auto.macros.push(m);
            }
        });
        self.open_automation();
        if let Some(w) = self.window() {
            w.set_automation_tab(0);
        }
        self.auto_selected = first;
        self.refresh_automation();
    }

    fn open_automation(&mut self) {
        self.auto_recording = None;
        self.refresh_automation();
        self.sync_variables(true);
        let Some(w) = self.window() else { return };
        if w.get_clips_open() {
            self.clips_action("close", 0, 0.0);
            w.set_clips_open(false);
        }
        if w.get_montage_open() {
            self.montage_action("close", 0, 0.0);
            w.set_montage_open(false);
        }
        w.set_automation_open(true);
    }

    /// Choices for the editors: scenes, sources and actions, in display order.
    fn automation_pickers(snapshot: &Project) -> AutomationPickers {
        let multi = snapshot.canvases.len() > 1;
        let scenes: Vec<(SceneId, String)> = snapshot
            .canvases
            .iter()
            .flat_map(|c| {
                snapshot.scenes_of(c.id).map(move |s| {
                    let name = if multi {
                        format!("{} · {}", c.name, s.name)
                    } else {
                        s.name.clone()
                    };
                    (s.id, name)
                })
            })
            .collect();
        let sources = snapshot
            .sources
            .iter()
            .map(|s| (s.id, s.name.clone()))
            .collect();
        let actions = actions::ACTIONS
            .iter()
            .filter(|a| a.in_palette && a.action != Action::OpenAutomation)
            .map(|a| (a.id.to_owned(), format!("{} — {}", a.category, a.title)))
            .collect();
        AutomationPickers {
            scenes,
            sources,
            actions,
            pads: snapshot
                .soundboard
                .pads()
                .map(|p| (p.id, p.name.clone()))
                .collect(),
        }
    }

    /// Rebuilds the Automation dialog's form. Its lists keep their models (only rows that
    /// differ are replaced), because the dialog refreshes twice a second and a new model makes
    /// Slint drop every row: with a dropdown open in a step, that panicked.
    fn refresh_automation(&mut self) {
        use crate::ui::{AutomationForm, MacroRow, StepRow, TriggerRow};
        use estream_project::{Step, Toggle, Trigger};
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let auto = &snapshot.automation;
        if self.auto_selected.is_none_or(|id| auto.find(id).is_none()) {
            self.auto_selected = auto.macros.first().map(|m| m.id);
        }
        let pickers = Self::automation_pickers(&snapshot);
        let games = self.clip_game_names();
        let runner = self.runner.as_ref();
        let rows: Vec<MacroRow> = auto
            .macros
            .iter()
            .map(|m| MacroRow {
                id: id_str(m.id),
                name: m.name.clone().into(),
                enabled: m.enabled,
                summary: estream_automation::trigger_summary(m, &snapshot).into(),
                running: runner.is_some_and(|r| r.is_running(m.id)),
                needs: self.macro_needs(m, &snapshot).into(),
            })
            .collect();
        let selected = self.auto_selected.and_then(|id| auto.find(id));
        let pos = |list: &[(SceneId, String)], id: SceneId| {
            list.iter()
                .position(|(s, _)| *s == id)
                .map_or(-1, |i| i as i32)
        };
        let source_pos = |id: SourceId| {
            pickers
                .sources
                .iter()
                .position(|(s, _)| *s == id)
                .map_or(-1, |i| i as i32)
        };
        let output_pos = |o: estream_project::OutputKind| {
            estream_project::OutputKind::ALL
                .iter()
                .position(|k| *k == o)
                .map_or(0, |i| i as i32)
        };
        let mode = |t: Toggle| Toggle::ALL.iter().position(|x| *x == t).unwrap_or(2) as i32;
        let conflicts = runner.map(|r| r.conflicts().to_vec()).unwrap_or_default();
        let triggers: Vec<TriggerRow> = selected
            .map(|m| {
                m.triggers
                    .iter()
                    .map(|t| {
                        let mut row = TriggerRow::default();
                        match t {
                            Trigger::Hotkey { chord } => {
                                row.kind = "hotkey".into();
                                row.text = if chord.is_empty() {
                                    SharedString::new()
                                } else {
                                    chord.to_string().into()
                                };
                                row.conflict = m.enabled && conflicts.contains(chord);
                            }
                            Trigger::WindowFocus { pattern } => {
                                row.kind = "focus".into();
                                row.text = pattern.clone().into();
                            }
                            Trigger::Interval { seconds } => {
                                row.kind = "interval".into();
                                row.number = *seconds as f32;
                            }
                            Trigger::SceneActivated { scene } => {
                                row.kind = "scene".into();
                                row.index = pos(&pickers.scenes, *scene);
                            }
                            Trigger::Output { output, started } => {
                                row.kind = "output".into();
                                row.index = output_pos(*output);
                                row.flag = *started;
                            }
                            Trigger::GameEvent { game, event } => {
                                row.kind = "game".into();
                                row.index = estream_project::GameEventKind::ALL
                                    .iter()
                                    .position(|k| k == event)
                                    .map_or(0, |i| i as i32);
                                row.game = game.as_ref().map_or(0, |g| {
                                    games.iter().position(|n| n == g).map_or(0, |i| i as i32)
                                });
                            }
                            Trigger::CountdownFinished { key } => {
                                row.kind = "countdown".into();
                                row.text = key.as_str().into();
                            }
                            Trigger::VariableChanged { key } => {
                                row.kind = "variable".into();
                                row.text = key.as_str().into();
                            }
                            Trigger::StreamEvent {
                                kind,
                                platform,
                                min_amount,
                            } => {
                                row.kind = "stream".into();
                                row.index = estream_project::StreamEventKind::ALL
                                    .iter()
                                    .position(|k| k == kind)
                                    .map_or(0, |i| i as i32);
                                row.game = platform.as_deref().map_or(0, |p| {
                                    STREAM_PLATFORMS
                                        .iter()
                                        .position(|k| *k == p)
                                        .map_or(0, |i| i as i32 + 1)
                                });
                                row.number = min_amount.unwrap_or(0.0) as f32;
                            }
                        }
                        row
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (armed, target) = (self.step_armed, self.step_target);
        // Where Add step puts steps, in words.
        let add_to = selected
            .zip(target)
            .and_then(|(m, t)| crate::macro_rows::branch_of(&m.steps, t))
            .map(|(when, then)| {
                let cond = estream_automation::condition_summary(&when, &snapshot);
                if then {
                    format!("Adding to: if {cond}")
                } else {
                    format!("Adding to: otherwise (not {cond})")
                }
            })
            .unwrap_or_default();
        let steps: Vec<StepRow> = selected
            .map(|m| {
                use crate::macro_rows::Role;
                let mut tree = m.steps.clone();
                let mut num = 0;
                crate::macro_rows::rows(&m.steps)
                    .iter()
                    .enumerate()
                    .map(|(at, r)| {
                        let mut row = StepRow {
                            depth: r.depth as i32,
                            armed: armed == Some(at),
                            target: target == Some(at),
                            ..Default::default()
                        };
                        match r.role {
                            Role::Otherwise => {
                                row.kind = "otherwise".into();
                                return row;
                            }
                            Role::End => {
                                row.kind = "end".into();
                                return row;
                            }
                            Role::Step | Role::If => {}
                        }
                        num += 1;
                        row.num = format!("{num}.").into();
                        let Some(s) = crate::macro_rows::step_mut(&mut tree, at) else {
                            return row;
                        };
                        let s: &Step = s;
                        match s {
                            Step::If { when, .. } => {
                                use estream_project::{Condition, Test};
                                row.kind = "if".into();
                                match when {
                                    Condition::Variable { key, test, value } => {
                                        row.mode = 0;
                                        row.text = key.as_str().into();
                                        row.text2 = value.as_str().into();
                                        row.test =
                                            Test::ALL.iter().position(|t| t == test).unwrap_or(0)
                                                as i32;
                                        row.flag = test.takes_value();
                                    }
                                    Condition::SceneOnProgram { scene } => {
                                        row.mode = 1;
                                        row.index = pos(&pickers.scenes, *scene);
                                    }
                                    Condition::OutputRunning { output } => {
                                        row.mode = 2;
                                        row.index = output_pos(*output);
                                    }
                                }
                            }
                            Step::Unknown(_) => row.kind = "unknown".into(),
                            Step::SwitchScene { scene, cut } => {
                                row.kind = "scene".into();
                                row.index = pos(&pickers.scenes, *scene);
                                row.flag = *cut;
                            }
                            Step::SourceVisible { source, mode: m } => {
                                row.kind = "visible".into();
                                row.index = source_pos(*source);
                                row.mode = mode(*m);
                            }
                            Step::SourceMute { source, mode: m } => {
                                row.kind = "mute".into();
                                row.index = source_pos(*source);
                                row.mode = mode(*m);
                            }
                            Step::Output { output, mode: m } => {
                                row.kind = "output".into();
                                row.index = output_pos(*output);
                                row.mode = mode(*m);
                            }
                            Step::SaveReplay => row.kind = "replay".into(),
                            Step::SaveClip { before, after } => {
                                row.kind = "clip".into();
                                row.number = *before as f32;
                                row.after = *after as f32;
                            }
                            Step::StudioTransition => row.kind = "studio".into(),
                            Step::Action { id } => {
                                row.kind = "action".into();
                                row.index = pickers
                                    .actions
                                    .iter()
                                    .position(|(a, _)| a == id)
                                    .map_or(-1, |i| i as i32);
                            }
                            Step::Wait { ms } => {
                                row.kind = "wait".into();
                                row.number = *ms as f32;
                            }
                            Step::PlayPad { pad } => {
                                row.kind = "pad".into();
                                row.index = pickers
                                    .pads
                                    .iter()
                                    .position(|(p, _)| p == pad)
                                    .map_or(-1, |i| i as i32);
                            }
                            Step::StopSounds => row.kind = "stop-sounds".into(),
                            Step::SetVariable { key, value } => {
                                row.kind = "variable".into();
                                row.text = key.as_str().into();
                                row.text2 = value.as_str().into();
                            }
                            Step::StartCountdown { key, spec } => {
                                row.kind = "countdown".into();
                                row.text = key.as_str().into();
                                row.text2 = spec.as_str().into();
                            }
                            Step::StopCountdown { key } => {
                                row.kind = "countdown-stop".into();
                                row.text = key.as_str().into();
                            }
                            Step::CycleVariable { key, back } => {
                                row.kind = "cycle".into();
                                row.text = key.as_str().into();
                                row.mode = i32::from(*back);
                            }
                            Step::ReloadSource { source } => {
                                row.kind = "reload".into();
                                row.index = source_pos(*source);
                            }
                        }
                        row
                    })
                    .collect()
            })
            .unwrap_or_default();
        let var_names: Vec<String> = snapshot.variables.iter().map(|v| v.name.clone()).collect();
        let m = &self.auto_models;
        let strings = |slot: &Rc<VecModel<SharedString>>, v: Vec<String>| {
            keep(slot, v.into_iter().map(SharedString::from).collect())
        };
        w.set_automation_form(AutomationForm {
            macros: keep(&m.macros, rows),
            selected: selected
                .and_then(|m| auto.macros.iter().position(|x| x.id == m.id))
                .map_or(-1, |i| i as i32),
            name: selected.map(|m| m.name.clone()).unwrap_or_default().into(),
            enabled: selected.is_some_and(|m| m.enabled),
            setup_only: selected.is_some_and(|m| m.setup_only),
            setup_name: self.collection_name().into(),
            triggers: keep(&m.triggers, triggers),
            steps: keep(&m.steps, steps),
            add_to: add_to.into(),
            var_names: strings(&m.vars, var_names.clone()),
            countdown_names: strings(
                &m.countdowns,
                snapshot
                    .variables
                    .iter()
                    .filter(|v| v.kind() == estream_project::VarKind::Countdown)
                    .map(|v| v.name.clone())
                    .collect(),
            ),
            cycle_names: strings(
                &m.cycles,
                snapshot
                    .variables
                    .iter()
                    .filter(|v| v.cycled(false).is_ok())
                    .map(|v| v.name.clone())
                    .collect(),
            ),
            check_names: strings(
                &m.checks,
                var_names
                    .into_iter()
                    .chain(
                        estream_project::variables::BUILT_IN
                            .iter()
                            .map(|s| (*s).to_owned()),
                    )
                    .chain(
                        estream_project::variables::CHANNEL
                            .iter()
                            .map(|s| (*s).to_owned()),
                    )
                    .collect(),
            ),
            test_names: strings(
                &m.tests,
                estream_project::Test::ALL
                    .iter()
                    .map(|t| t.label().to_owned())
                    .collect(),
            ),
            scene_names: strings(
                &m.scenes,
                pickers.scenes.iter().map(|(_, n)| n.clone()).collect(),
            ),
            source_names: strings(
                &m.sources,
                pickers.sources.iter().map(|(_, n)| n.clone()).collect(),
            ),
            output_names: strings(
                &m.outputs,
                estream_project::OutputKind::ALL
                    .iter()
                    .map(|o| o.label().to_owned())
                    .collect(),
            ),
            action_names: strings(
                &m.actions,
                pickers.actions.iter().map(|(_, n)| n.clone()).collect(),
            ),
            event_names: strings(
                &m.events,
                estream_project::GameEventKind::ALL
                    .iter()
                    .map(|k| k.label().to_owned())
                    .collect(),
            ),
            game_names: strings(&m.games, games.clone()),
            stream_event_names: strings(
                &m.stream_events,
                estream_project::StreamEventKind::ALL
                    .iter()
                    .map(|k| k.label().to_owned())
                    .collect(),
            ),
            pad_names: strings(
                &m.pads,
                pickers.pads.iter().map(|(_, n)| n.clone()).collect(),
            ),
            recording: self.auto_recording.map_or(-1, |i| i as i32),
            error: selected
                .and_then(|m| runner.and_then(|r| r.last_error(m.id)))
                .unwrap_or_default()
                .into(),
            running: selected.is_some_and(|m| runner.is_some_and(|r| r.is_running(m.id))),
        });
    }

    /// Applies `change` to the collection's automation (one undoable command).
    fn change_automation(
        &mut self,
        change: impl FnOnce(&mut estream_project::Automation, &Project),
    ) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let mut automation = snapshot.automation.clone();
        change(&mut automation, &snapshot);
        if automation != snapshot.automation {
            self.exec(Command::SetAutomation { automation });
        }
        self.refresh_automation();
    }

    /// Applies `change` to the selected macro.
    fn change_macro(
        &mut self,
        change: impl FnOnce(&mut estream_project::Macro, &AutomationPickers),
    ) {
        let Some(id) = self.auto_selected else { return };
        self.change_automation(|auto, snapshot| {
            let pickers = Self::automation_pickers(snapshot);
            if let Some(m) = auto.macros.iter_mut().find(|m| m.id == id) {
                change(m, &pickers);
            }
        });
    }

    pub fn automation_edit(&mut self, field: &str, index: i32, value: f32) {
        use estream_project::{Chord, Macro, OutputKind, Step, Toggle, Trigger};
        let i = index.max(0) as usize;
        let n = value.round().max(0.0) as usize;
        let toggle = |n: usize| Toggle::ALL.get(n).copied().unwrap_or_default();
        let output = |n: usize| OutputKind::ALL.get(n).copied().unwrap_or_default();
        let target = self.step_target;
        match field {
            "close" => self.auto_recording = None,
            "select" => {
                self.auto_recording = None;
                self.step_target = None;
                self.step_armed = None;
                self.auto_selected = self
                    .engine
                    .as_ref()
                    .and_then(|e| e.snapshot().automation.macros.get(i).map(|m| m.id));
                self.refresh_automation();
            }
            "add" => {
                let mut m = Macro::new("");
                let id = m.id;
                self.change_automation(|auto, _| {
                    m.name = unique_name("Macro", auto.macros.iter().map(|m| m.name.as_str()));
                    m.triggers.push(Trigger::Hotkey {
                        chord: Chord::default(),
                    });
                    auto.macros.push(m);
                });
                self.auto_selected = Some(id);
                self.auto_recording = Some(0);
                self.refresh_automation();
            }
            // A copy of the selected macro, after it. Its hotkeys start unset, so one press
            // doesn't run both.
            "duplicate" => {
                let Some(src) = self.selected_macro() else {
                    return;
                };
                let mut m = Macro::new("");
                let id = m.id;
                self.change_automation(|auto, _| {
                    m.name = unique_name(
                        &format!("{} copy", src.name),
                        auto.macros.iter().map(|m| m.name.as_str()),
                    );
                    m.enabled = src.enabled;
                    m.setup_only = src.setup_only;
                    m.steps = src.steps.clone();
                    m.triggers = src
                        .triggers
                        .iter()
                        .map(|t| match t {
                            Trigger::Hotkey { .. } => Trigger::Hotkey {
                                chord: Chord::default(),
                            },
                            other => other.clone(),
                        })
                        .collect();
                    let at = auto
                        .macros
                        .iter()
                        .position(|x| x.id == src.id)
                        .map_or(auto.macros.len(), |i| i + 1);
                    auto.macros.insert(at, m);
                });
                self.auto_selected = Some(id);
                self.refresh_automation();
            }
            "remove" => {
                let id = self.auto_selected.take();
                self.change_automation(|auto, _| auto.macros.retain(|m| Some(m.id) != id));
            }
            "enable" => self.change_automation(|auto, _| {
                if let Some(m) = auto.macros.get_mut(i) {
                    m.enabled = value > 0.5;
                }
            }),
            // Shared macros are saved to the shared file by `tick_shared_macros`.
            "setup-only" => self.change_macro(|m, _| m.setup_only = value > 0.5),
            "run" => {
                if let (Some(id), Some(mut runner)) = (self.auto_selected, self.runner.take()) {
                    runner.run(self, id, Instant::now());
                    self.runner = Some(runner);
                }
                self.refresh_automation();
            }
            "trigger-add" => {
                self.change_macro(|m, p| {
                    m.triggers.push(match index {
                        0 => Trigger::Hotkey {
                            chord: Chord::default(),
                        },
                        1 => Trigger::WindowFocus {
                            pattern: String::new(),
                        },
                        2 => Trigger::Interval { seconds: 300 },
                        3 => Trigger::SceneActivated {
                            scene: p.scenes.first().map_or_else(SceneId::new, |s| s.0),
                        },
                        5 => Trigger::GameEvent {
                            game: None,
                            event: estream_project::GameEventKind::Kill,
                        },
                        6 => Trigger::CountdownFinished {
                            key: "start".into(),
                        },
                        7 => Trigger::VariableChanged { key: "game".into() },
                        8 => Trigger::StreamEvent {
                            kind: estream_project::StreamEventKind::Follow,
                            platform: None,
                            min_amount: None,
                        },
                        _ => Trigger::Output {
                            output: OutputKind::Stream,
                            started: true,
                        },
                    })
                });
                if index == 0 {
                    let count = self.selected_macro().map_or(0, |m| m.triggers.len());
                    self.auto_recording = count.checked_sub(1);
                    self.refresh_automation();
                }
            }
            "trigger-remove" => {
                self.auto_recording = None;
                self.change_macro(|m, _| {
                    if i < m.triggers.len() {
                        m.triggers.remove(i);
                    }
                })
            }
            "trigger-record" => {
                self.auto_recording = Some(i);
                self.refresh_automation();
            }
            "trigger-seconds" => self.change_macro(|m, _| {
                if let Some(Trigger::Interval { seconds }) = m.triggers.get_mut(i) {
                    *seconds = (value.round() as u32).max(1);
                }
            }),
            "trigger-scene" => self.change_macro(|m, p| {
                if let (Some(Trigger::SceneActivated { scene }), Some((id, _))) =
                    (m.triggers.get_mut(i), p.scenes.get(n))
                {
                    *scene = *id;
                }
            }),
            "trigger-output" => self.change_macro(|m, _| {
                if let Some(Trigger::Output { output: o, .. }) = m.triggers.get_mut(i) {
                    *o = output(n);
                }
            }),
            "trigger-started" => self.change_macro(|m, _| {
                if let Some(Trigger::Output { started, .. }) = m.triggers.get_mut(i) {
                    *started = value > 0.5;
                }
            }),
            "trigger-event" => self.change_macro(|m, _| {
                if let (Some(Trigger::GameEvent { event, .. }), Some(kind)) = (
                    m.triggers.get_mut(i),
                    estream_project::GameEventKind::ALL.get(n),
                ) {
                    *event = *kind;
                }
            }),
            "trigger-stream-kind" => self.change_macro(|m, _| {
                if let (Some(Trigger::StreamEvent { kind, .. }), Some(k)) = (
                    m.triggers.get_mut(i),
                    estream_project::StreamEventKind::ALL.get(n),
                ) {
                    *kind = *k;
                }
            }),
            "trigger-stream-platform" => self.change_macro(|m, _| {
                // 0 is "Any platform".
                if let Some(Trigger::StreamEvent { platform, .. }) = m.triggers.get_mut(i) {
                    *platform = n
                        .checked_sub(1)
                        .and_then(|k| STREAM_PLATFORMS.get(k))
                        .map(|p| (*p).to_owned());
                }
            }),
            "trigger-stream-min" => self.change_macro(|m, _| {
                if let Some(Trigger::StreamEvent { min_amount, .. }) = m.triggers.get_mut(i) {
                    *min_amount = (value > 0.0).then_some(f64::from(value));
                }
            }),
            "trigger-game" => {
                // 0 is "Any game".
                let name = (n > 0)
                    .then(|| self.clip_game_names().get(n).cloned())
                    .flatten();
                self.change_macro(|m, _| {
                    if let Some(Trigger::GameEvent { game, .. }) = m.triggers.get_mut(i) {
                        *game = name;
                    }
                })
            }
            "step-add" => {
                // A new Next option step starts on the first variable it can cycle.
                let cycle_key = self
                    .engine
                    .as_ref()
                    .and_then(|e| {
                        e.snapshot()
                            .variables
                            .iter()
                            .find(|v| v.cycled(false).is_ok())
                            .map(|v| v.name.clone())
                    })
                    .unwrap_or_else(|| "game".into());
                self.change_macro(move |m, p| {
                    let scene = p.scenes.first().map_or_else(SceneId::new, |s| s.0);
                    let source = p.sources.first().map_or_else(SourceId::new, |s| s.0);
                    let step = match index {
                        15 => Step::If {
                            when: estream_project::Condition::default(),
                            then: Vec::new(),
                            otherwise: Vec::new(),
                        },
                        0 => Step::SwitchScene { scene, cut: false },
                        1 => Step::SourceVisible {
                            source,
                            mode: Toggle::Toggle,
                        },
                        2 => Step::SourceMute {
                            source,
                            mode: Toggle::Toggle,
                        },
                        3 => Step::Output {
                            output: OutputKind::Record,
                            mode: Toggle::Toggle,
                        },
                        4 => Step::SaveReplay,
                        5 => Step::StudioTransition,
                        6 => Step::Action {
                            id: p.actions.first().map(|a| a.0.clone()).unwrap_or_default(),
                        },
                        8 => Step::SaveClip {
                            before: 20,
                            after: 5,
                        },
                        9 => match p.pads.first() {
                            Some((pad, _)) => Step::PlayPad { pad: *pad },
                            None => return,
                        },
                        10 => Step::StopSounds,
                        11 => Step::SetVariable {
                            key: "game".into(),
                            value: String::new(),
                        },
                        12 => Step::StartCountdown {
                            key: "start".into(),
                            spec: "5".into(),
                        },
                        13 => Step::StopCountdown {
                            key: "start".into(),
                        },
                        14 => Step::ReloadSource {
                            source: p.sources.first().map_or_else(SourceId::new, |s| s.0),
                        },
                        16 => Step::CycleVariable {
                            key: cycle_key,
                            back: false,
                        },
                        _ => Step::Wait { ms: 1000 },
                    };
                    crate::macro_rows::add(&mut m.steps, target, step);
                });
            }
            // Where Add step adds: an If or Otherwise row's branch, or (again) the end.
            "step-target" => {
                self.step_target = (self.step_target != Some(i)).then_some(i);
                self.refresh_automation();
            }
            "step-remove" => {
                // An If with steps in it goes on the second click.
                let holds = self
                    .selected_macro()
                    .and_then(|m| {
                        let mut steps = m.steps.clone();
                        crate::macro_rows::step_mut(&mut steps, i)
                            .map(|s| crate::macro_rows::inside(s))
                    })
                    .unwrap_or(0);
                if holds > 0 && self.step_armed != Some(i) {
                    self.step_armed = Some(i);
                    self.refresh_automation();
                    return;
                }
                self.step_armed = None;
                self.step_target = None;
                self.change_macro(|m, _| {
                    crate::macro_rows::remove(&mut m.steps, i);
                });
            }
            "step-copy" => {
                self.step_armed = None;
                self.step_target = None;
                self.change_macro(|m, _| {
                    crate::macro_rows::duplicate(&mut m.steps, i);
                });
            }
            "step-up" => {
                self.step_target = None;
                self.change_macro(|m, _| {
                    crate::macro_rows::move_up(&mut m.steps, i);
                });
            }
            "step-down" => {
                self.step_target = None;
                self.change_macro(|m, _| {
                    crate::macro_rows::move_down(&mut m.steps, i);
                });
            }
            "if-kind" => self.change_macro(|m, p| {
                use estream_project::Condition;
                if let Some(Step::If { when, .. }) = crate::macro_rows::step_mut(&mut m.steps, i) {
                    *when = match n {
                        1 => Condition::SceneOnProgram {
                            scene: p.scenes.first().map_or_else(SceneId::new, |s| s.0),
                        },
                        2 => Condition::OutputRunning {
                            output: OutputKind::Stream,
                        },
                        _ => Condition::default(),
                    };
                }
            }),
            "if-test" => self.change_macro(|m, _| {
                if let Some(Step::If {
                    when: estream_project::Condition::Variable { test, .. },
                    ..
                }) = crate::macro_rows::step_mut(&mut m.steps, i)
                    && let Some(t) = estream_project::Test::ALL.get(n)
                {
                    *test = *t;
                }
            }),
            "if-scene" => self.change_macro(|m, p| {
                if let (
                    Some(Step::If {
                        when: estream_project::Condition::SceneOnProgram { scene },
                        ..
                    }),
                    Some((id, _)),
                ) = (
                    crate::macro_rows::step_mut(&mut m.steps, i),
                    p.scenes.get(n),
                ) {
                    *scene = *id;
                }
            }),
            "if-output" => self.change_macro(|m, _| {
                if let Some(Step::If {
                    when: estream_project::Condition::OutputRunning { output: o },
                    ..
                }) = crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *o = output(n);
                }
            }),
            "step-scene" => self.change_macro(|m, p| {
                if let (Some(Step::SwitchScene { scene, .. }), Some((id, _))) = (
                    crate::macro_rows::step_mut(&mut m.steps, i),
                    p.scenes.get(n),
                ) {
                    *scene = *id;
                }
            }),
            "step-cut" => self.change_macro(|m, _| {
                if let Some(Step::SwitchScene { cut, .. }) =
                    crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *cut = value > 0.5;
                }
            }),
            "step-source" => self.change_macro(|m, p| {
                let Some((id, _)) = p.sources.get(n) else {
                    return;
                };
                if let Some(
                    Step::SourceVisible { source, .. }
                    | Step::SourceMute { source, .. }
                    | Step::ReloadSource { source },
                ) = crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *source = *id;
                }
            }),
            "step-mode" => self.change_macro(|m, _| {
                if let Some(
                    Step::SourceVisible { mode, .. }
                    | Step::SourceMute { mode, .. }
                    | Step::Output { mode, .. },
                ) = crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *mode = toggle(n);
                } else if let Some(Step::CycleVariable { back, .. }) =
                    crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *back = n == 1;
                }
            }),
            "step-output" => self.change_macro(|m, _| {
                if let Some(Step::Output { output: o, .. }) =
                    crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *o = output(n);
                }
            }),
            "step-action" => self.change_macro(|m, p| {
                if let (Some(Step::Action { id }), Some((action, _))) = (
                    crate::macro_rows::step_mut(&mut m.steps, i),
                    p.actions.get(n),
                ) {
                    *id = action.clone();
                }
            }),
            "step-pad" => self.change_macro(|m, p| {
                if let (Some(Step::PlayPad { pad }), Some((id, _))) =
                    (crate::macro_rows::step_mut(&mut m.steps, i), p.pads.get(n))
                {
                    *pad = *id;
                }
            }),
            "step-ms" => self.change_macro(|m, _| {
                if let Some(Step::Wait { ms }) = crate::macro_rows::step_mut(&mut m.steps, i) {
                    *ms = value.round().max(0.0) as u32;
                }
            }),
            "step-clip-before" => self.change_macro(|m, _| {
                if let Some(Step::SaveClip { before, .. }) =
                    crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *before = (value.round() as u32).clamp(1, 600);
                }
            }),
            "step-clip-after" => self.change_macro(|m, _| {
                if let Some(Step::SaveClip { after, .. }) =
                    crate::macro_rows::step_mut(&mut m.steps, i)
                {
                    *after = (value.round() as u32).min(60);
                }
            }),
            _ => {}
        }
    }

    pub fn automation_text(&mut self, field: &str, index: i32, text: &str) {
        use estream_project::{Step, Trigger};
        let i = index.max(0) as usize;
        match field {
            "name" if !text.trim().is_empty() => {
                let name = text.trim().to_owned();
                self.change_macro(|m, _| m.name = name);
            }
            "trigger-pattern" => {
                let pattern = text.to_owned();
                self.change_macro(|m, _| {
                    if let Some(Trigger::WindowFocus { pattern: p }) = m.triggers.get_mut(i) {
                        *p = pattern;
                    }
                });
            }
            "trigger-countdown" => {
                let name = text.trim().to_owned();
                self.change_macro(|m, _| {
                    if let Some(
                        Trigger::CountdownFinished { key } | Trigger::VariableChanged { key },
                    ) = m.triggers.get_mut(i)
                    {
                        *key = name;
                    }
                });
            }
            "step-key" => {
                let name = text.trim().to_owned();
                self.change_macro(|m, _| {
                    if let Some(
                        Step::SetVariable { key, .. }
                        | Step::StartCountdown { key, .. }
                        | Step::StopCountdown { key }
                        | Step::CycleVariable { key, .. },
                    ) = crate::macro_rows::step_mut(&mut m.steps, i)
                    {
                        *key = name;
                    }
                });
            }
            "if-key" | "if-value" => {
                let (is_key, t) = (field == "if-key", text.to_owned());
                self.change_macro(|m, _| {
                    if let Some(Step::If {
                        when: estream_project::Condition::Variable { key, value, .. },
                        ..
                    }) = crate::macro_rows::step_mut(&mut m.steps, i)
                    {
                        if is_key {
                            *key = t.trim().to_owned();
                        } else {
                            *value = t;
                        }
                    }
                });
            }
            "step-value" => {
                let v = text.to_owned();
                self.change_macro(|m, _| match crate::macro_rows::step_mut(&mut m.steps, i) {
                    Some(Step::SetVariable { value, .. }) => *value = v,
                    Some(Step::StartCountdown { spec, .. }) => *spec = v,
                    _ => {}
                });
            }
            _ => {}
        }
    }

    /// A key press while a hotkey is being recorded: Esc cancels, a modifier on its own keeps
    /// listening, and a bare letter is refused (it would block typing everywhere).
    fn recorded_hotkey(
        &mut self,
        text: &str,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    ) -> Recorded {
        if text == "\u{1b}" {
            return Recorded::Cancelled;
        }
        let Some(chord) =
            estream_automation::hotkeys::chord_from_slint(text, ctrl, alt, shift, meta)
        else {
            return Recorded::Listening;
        };
        let special = chord.key.starts_with('F') && chord.key.len() > 1
            || chord.key.starts_with("Num")
            || chord.key.starts_with("Media")
            || matches!(chord.key.as_str(), "Pause" | "ScrollLock" | "Insert")
            // Mouse buttons don't block typing.
            || estream_automation::hotkeys::is_mouse(&chord.key);
        if !(ctrl || alt || meta || special) {
            self.toast(
                "Use Ctrl, Alt or Win with that key (it would block typing everywhere)".into(),
                false,
            );
            return Recorded::Listening;
        }
        Recorded::Chord(chord)
    }

    /// A key press while recording a hotkey.
    pub fn automation_key(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) {
        use estream_project::Trigger;
        let Some(index) = self.auto_recording else {
            return;
        };
        let chord = match self.recorded_hotkey(text, ctrl, alt, shift, meta) {
            Recorded::Listening => return,
            Recorded::Cancelled => {
                self.auto_recording = None;
                self.refresh_automation();
                return;
            }
            Recorded::Chord(c) => c,
        };
        self.auto_recording = None;
        self.change_macro(|m, _| {
            if let Some(Trigger::Hotkey { chord: c }) = m.triggers.get_mut(index) {
                *c = chord;
            }
        });
    }

    /// "Any game", then the integrated games, games with clips and games the user added.
    fn clip_game_names(&self) -> Vec<String> {
        let mut names = vec![
            "Counter-Strike 2".to_owned(),
            "Dota 2".to_owned(),
            "League of Legends".to_owned(),
        ];
        names.extend(self.clipper.library.games());
        names.extend(
            self.settings
                .clips
                .user_games
                .iter()
                .map(|g| g.name.clone()),
        );
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.to_lowercase()));
        std::iter::once("Any game".to_owned())
            .chain(names)
            .collect()
    }

    fn selected_macro(&self) -> Option<estream_project::Macro> {
        let id = self.auto_selected?;
        self.engine
            .as_ref()?
            .snapshot()
            .automation
            .find(id)
            .cloned()
    }

    // ------------------------------------------------------------ virtual camera

    /// The canvas the virtual camera shows (the configured one if it still exists).
    fn vcam_canvas(&self) -> Option<CanvasId> {
        let snapshot = self.engine.as_ref()?.snapshot();
        self.settings
            .vcam_canvas
            .filter(|c| snapshot.canvas(*c).is_some())
            .or_else(|| snapshot.canvases.first().map(|c| c.id))
    }

    fn toggle_vcam(&mut self) {
        if let Some(cam) = self.vcam.take() {
            cam.stop();
            self.toast("Virtual camera off".into(), false);
            self.update_vcam();
            return;
        }
        if self.vcam_install.is_some() {
            return; // waiting for the permission prompt
        }
        if !estream_vcam::control::supported() {
            self.toast(
                format!("The virtual camera {}", estream_vcam::control::UNSUPPORTED),
                true,
            );
            return;
        }
        // On Linux there is nothing to install: the camera explains a missing module itself.
        match estream_vcam::control::registration() {
            estream_vcam::control::Registration::Installed => self.start_vcam(),
            _ if !cfg!(windows) => self.start_vcam(),
            _ => self.install_vcam(true),
        }
    }

    /// Registers the camera component (shows Windows' permission prompt) on a helper thread.
    fn install_vcam(&mut self, start_after: bool) {
        let Some(dll) = estream_vcam::control::dll_path() else {
            self.toast("estream_vcam.dll is missing next to Clutch".into(), true);
            return;
        };
        if self.vcam_install.is_some() {
            return;
        }
        self.toast(
            "Windows will ask for permission once to install Clutch's virtual camera".into(),
            false,
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("estream-vcam-install".into())
            .spawn(move || {
                let _ = tx.send(estream_vcam::control::install(&dll).map_err(|e| e.to_string()));
            });
        if spawned.is_ok() {
            self.vcam_install = Some((rx, start_after));
        }
        self.update_vcam();
    }

    fn start_vcam(&mut self) {
        let (Some(engine), Some(canvas)) = (&self.engine, self.vcam_canvas()) else {
            return;
        };
        self.vcam_error_shown = false;
        self.vcam = Some(estream_media::vcam::VirtualCamOutput::start(engine, canvas));
        self.toast(
            "Virtual camera on — pick “Clutch Virtual Camera” in your call app".into(),
            false,
        );
        self.update_vcam();
    }

    /// Install results, camera failures and the top bar button.
    fn update_vcam(&mut self) {
        use estream_media::vcam::VcamState;
        if let Some((rx, start_after)) = &self.vcam_install
            && let Ok(result) = rx.try_recv()
        {
            let start_after = *start_after;
            self.vcam_install = None;
            match result {
                Ok(()) if start_after => self.start_vcam(),
                Ok(()) => self.toast("Virtual camera installed".into(), false),
                Err(e) => self.toast(format!("Couldn't install the virtual camera: {e}"), true),
            }
            self.refresh_settings_form();
        }
        let state = self.vcam.as_ref().map(|c| c.state());
        if let Some(VcamState::Failed(e)) = &state {
            if !self.vcam_error_shown {
                self.vcam_error_shown = true;
                self.toast(format!("The virtual camera stopped: {e}"), true);
            }
            self.vcam = None;
        }
        let Some(w) = self.window() else { return };
        let (code, tip) = match (&state, self.vcam_install.is_some()) {
            (_, true) => (1, "Installing the virtual camera…"),
            (Some(VcamState::Starting), _) => (1, "Starting the virtual camera…"),
            // Linux's loopback device can't tell whether an app is watching.
            (Some(VcamState::On), _) if !cfg!(windows) => (2, "Virtual camera on — click to stop"),
            (Some(VcamState::On), _) => {
                (2, "Virtual camera on (no app is using it) — click to stop")
            }
            (Some(VcamState::InUse), _) => (3, "Virtual camera in use — click to stop"),
            _ => (0, "Start virtual camera"),
        };
        w.set_vcam_state(code);
        w.set_vcam_tooltip(tip.into());
    }

    /// Settings: what the camera component's install looks like.
    fn vcam_status(&self) -> (bool, String) {
        use estream_vcam::control::{self, Registration};
        if !control::supported() {
            let mut reason = control::UNSUPPORTED.to_owned();
            if let Some(first) = reason.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            return (false, format!("{reason}."));
        }
        #[cfg(target_os = "linux")]
        return match control::loopback_device() {
            Some(device) => (true, format!("Ready: {}.", device.display())),
            None => (
                false,
                format!("The virtual camera {}.", control::UNSUPPORTED),
            ),
        };
        #[allow(unreachable_code)]
        if control::dll_path().is_none() {
            return (
                false,
                "estream_vcam.dll wasn't found next to Clutch.".into(),
            );
        }
        match control::registration() {
            Registration::Installed => (true, "Installed.".into()),
            Registration::Missing => (
                false,
                "Not installed yet. It installs the first time you start the camera.".into(),
            ),
            Registration::Elsewhere(p) => (
                true,
                format!(
                    "Installed for another copy of Clutch ({}). Reinstall to use this one.",
                    p.display()
                ),
            ),
        }
    }

    // ------------------------------------------------------------ remote control

    /// Starts, restarts or stops the remote control server to match the settings.
    fn apply_remote(&mut self) {
        if let Some(api) = self.api.take() {
            api.invalidate();
        }
        self.api_error.clear();
        let remote = &mut self.settings.remote;
        if !remote.enabled {
            return;
        }
        if remote.auth && remote.password.is_empty() {
            remote.generate_password();
            self.settings.save(&self.paths.settings());
        }
        let remote = &self.settings.remote;
        let password = remote.auth.then(|| remote.password.clone());
        match estream_api::Api::start(remote.port, password) {
            Ok(api) => self.api = Some(api),
            Err(e) => {
                tracing::warn!(error = %e, "remote control server didn't start");
                self.api_error = e.to_string();
            }
        }
    }

    fn tick_api(&mut self) {
        if self.remote_restart_at.is_some_and(|t| Instant::now() >= t) {
            self.remote_restart_at = None;
            self.apply_remote();
            self.refresh_settings_form();
        }
        if let Some(mut api) = self.api.take() {
            api.tick(self);
            self.api = Some(api);
        }
        if self.mcp_restart_at.is_some_and(|t| Instant::now() >= t) {
            self.mcp_restart_at = None;
            self.apply_mcp();
            self.refresh_settings_form();
        }
        if let Some(mut mcp) = self.mcp.take() {
            let allow = self.settings.mcp.allow_outputs;
            mcp.tick(self, allow);
            self.mcp = Some(mcp);
        }
        self.tick_mcp_details();
    }

    /// Starts, restarts or stops the AI assistant endpoint to match the settings.
    fn apply_mcp(&mut self) {
        self.mcp = None;
        self.mcp_error.clear();
        if !self.settings.mcp.enabled {
            return;
        }
        if self.settings.mcp.token.is_empty() {
            self.settings.mcp.generate_token();
            self.settings.save(&self.paths.settings());
        }
        let mcp = &self.settings.mcp;
        match estream_api::Mcp::start(mcp.port, mcp.token.clone()) {
            Ok(m) => self.mcp = Some(m),
            Err(e) => {
                tracing::warn!(error = %e, port = mcp.port, "AI assistant endpoint didn't start");
                self.mcp_error = if e.kind() == std::io::ErrorKind::AddrInUse {
                    format!("port {} is in use by another app", mcp.port)
                } else {
                    e.to_string()
                };
            }
        }
    }

    /// One line for Settings: the endpoint and which assistants are connected.
    fn mcp_status(&self) -> String {
        if !self.settings.mcp.enabled {
            return "Off".into();
        }
        if !self.mcp_error.is_empty() {
            return format!("Not running: {}", self.mcp_error);
        }
        let Some(mcp) = &self.mcp else {
            return "Starting…".into();
        };
        let clients = mcp.clients();
        let who = if clients.is_empty() {
            "no assistant connected".to_owned()
        } else {
            format!("connected: {}", clients.join(", "))
        };
        format!("http://127.0.0.1:{}/mcp · {who}", mcp.port())
    }

    /// The connection for an assistant: `http` for clients that take a URL, otherwise the
    /// command that starts the stdio bridge.
    fn mcp_connection(&self, http: bool) -> String {
        let mcp = &self.settings.mcp;
        let url = format!("http://127.0.0.1:{}/mcp", mcp.port);
        let server = if http {
            serde_json::json!({
                "type": "http",
                "url": url,
                "headers": { "Authorization": format!("Bearer {}", mcp.token) },
            })
        } else {
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "clutch".into());
            serde_json::json!({ "command": exe, "args": ["--mcp-stdio"] })
        };
        let config = serde_json::json!({ "mcpServers": { "clutch": server } });
        serde_json::to_string_pretty(&config).unwrap_or_default()
    }

    /// One line for Settings: where clients connect and how many are connected.
    fn remote_status(&self) -> String {
        if !self.settings.remote.enabled {
            return "Off".into();
        }
        if !self.api_error.is_empty() {
            return format!("Not running: {}", self.api_error);
        }
        let Some(api) = &self.api else {
            return "Starting…".into();
        };
        let host = local_ip().unwrap_or_else(|| "localhost".into());
        let clients = match api.client_count() {
            0 => "no clients connected".to_owned(),
            1 => "1 client connected".to_owned(),
            n => format!("{n} clients connected"),
        };
        format!("ws://{host}:{} · {clients}", api.port())
    }

    // ------------------------------------------------------------ browser sources

    /// The id of the selected source if it is a browser source.
    fn selected_browser(&self) -> Option<String> {
        let snapshot = self.engine.as_ref()?.snapshot();
        let source = self
            .current_source(&snapshot)
            .and_then(|id| snapshot.source(id))
            .filter(|s| s.kind == "browser")?;
        Some(source.id.to_string())
    }

    /// Whether a browser source is selected, and its page status.
    fn browser_inspect(&self) -> (bool, String) {
        use estream_capture::media::browser::{HelperState, host};
        let Some(id) = self.selected_browser() else {
            return (false, String::new());
        };
        let status = match host().page(&id) {
            None => return (true, String::new()),
            Some((_, HelperState::Missing(e), _)) => e,
            Some((_, HelperState::Restarting, _)) => "Browser stopped; restarting…".into(),
            Some((page, _, _)) => match (page.error, page.loaded) {
                (Some(e), _) => e,
                (None, true) => "Page loaded".into(),
                (None, false) => "Loading…".into(),
            },
        };
        (true, status)
    }

    pub fn browser_reload(&mut self) {
        if let Some(id) = self.selected_browser() {
            estream_capture::media::browser::reload(&id);
        }
    }

    // ------------------------------------------------------------ video filters

    /// Inspector rows for the selected source's video filters.
    fn refresh_video_filters(&self, w: &AppWindow, snapshot: &Project) {
        use estream_gpu::filter::{self, KINDS};
        let source = self
            .current_source(snapshot)
            .and_then(|id| snapshot.source(id))
            .filter(|s| {
                self.engine
                    .as_ref()
                    .and_then(|e| e.registry().get(&s.kind))
                    .is_some_and(|t| t.has_video())
            });
        let Some(source) = source else {
            w.set_video_filter_kinds(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            self.video_filters_model.clear();
            return;
        };
        let mut kinds = vec![SharedString::from("+ Add filter…")];
        kinds.extend(KINDS.iter().map(|k| SharedString::from(k.name)));
        w.set_video_filter_kinds(ModelRc::new(VecModel::from(kinds)));
        let rows: Vec<(VideoFilterRow, Vec<FilterParamRow>)> = source
            .filters
            .iter()
            .filter_map(|f| {
                let info = filter::kind(&f.kind)?;
                let value = |key: &str, default: f32| {
                    f.settings
                        .get(key)
                        .and_then(|v| v.as_f64())
                        .map_or(default, |v| v as f32)
                };
                let params: Vec<FilterParamRow> = info
                    .params
                    .iter()
                    .map(|p| FilterParamRow {
                        key: p.key.into(),
                        label: p.label.into(),
                        value: value(p.key, p.default),
                        minimum: p.min,
                        maximum: p.max,
                        step: p.step,
                        unit: p.unit.into(),
                        percent: p.percent,
                        choices: ModelRc::default(),
                        note: SharedString::new(),
                        ..Default::default()
                    })
                    .collect();
                let file = f
                    .settings
                    .get("file")
                    .and_then(|v| v.as_str())
                    .map(|p| {
                        std::path::Path::new(p)
                            .file_name()
                            .map_or(p.to_owned(), |n| n.to_string_lossy().into_owned())
                    })
                    .unwrap_or_default();
                let row = VideoFilterRow {
                    id: f.id.clone().into(),
                    name: info.name.into(),
                    enabled: f.enabled,
                    params: ModelRc::default(),
                    file_label: info.file.map_or("", |f| f.label).into(),
                    file: file.into(),
                    code: info.code,
                };
                Some((row, params))
            })
            .collect();
        sync_filter_model(
            &self.video_filters_model,
            rows,
            |r| &r.id,
            |r| &mut r.params,
        );
    }

    /// Applies `change` to the selected source's video filters (one undoable step).
    fn update_video_filters(&mut self, change: impl FnOnce(&mut Vec<estream_project::FilterDef>)) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(source) = self.current_source(&snapshot) else {
            return;
        };
        let Some(def) = snapshot.source(source) else {
            return;
        };
        let mut filters = def.filters.clone();
        change(&mut filters);
        if filters != def.filters {
            self.exec(Command::SetSourceFilters { source, filters });
        }
    }

    pub fn vfilter_add(&mut self, index: i32) {
        let Some(kind) = estream_gpu::filter::KINDS.get(index.max(0) as usize) else {
            return;
        };
        let id = uuid::Uuid::now_v7().to_string();
        let settings = if kind.code {
            serde_json::json!({ "code": estream_gpu::EXAMPLE_CUSTOM_FILTER })
        } else {
            serde_json::json!({})
        };
        self.update_video_filters(|f| {
            f.push(estream_project::FilterDef {
                id: id.clone(),
                kind: kind.kind.into(),
                enabled: true,
                settings,
            })
        });
        // Filters that need a file ask for it right away.
        if kind.file.is_some() {
            self.vfilter_browse(&id);
        }
    }

    pub fn vfilter_remove(&mut self, id: &str) {
        self.update_video_filters(|f| f.retain(|x| x.id != id));
    }

    pub fn vfilter_toggle(&mut self, id: &str, enabled: bool) {
        self.update_video_filters(|f| {
            if let Some(x) = f.iter_mut().find(|x| x.id == id) {
                x.enabled = enabled;
            }
        });
    }

    pub fn vfilter_param(&mut self, id: &str, key: &str, value: f32) {
        self.update_video_filters(|f| {
            if let Some(x) = f.iter_mut().find(|x| x.id == id) {
                if !x.settings.is_object() {
                    x.settings = serde_json::json!({});
                }
                x.settings[key] = serde_json::Value::from(value as f64);
            }
        });
    }

    pub fn vfilter_move(&mut self, id: &str, up: bool) {
        self.update_video_filters(|f| {
            if let Some(i) = f.iter().position(|x| x.id == id) {
                let j = if up {
                    i.checked_sub(1)
                } else {
                    (i + 1 < f.len()).then_some(i + 1)
                };
                if let Some(j) = j {
                    f.swap(i, j);
                }
            }
        });
    }

    pub fn vfilter_browse(&mut self, id: &str) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(def) = self
            .current_source(&snapshot)
            .and_then(|s| snapshot.source(s))
            .and_then(|s| s.filters.iter().find(|f| f.id == id))
        else {
            return;
        };
        let Some(file) = estream_gpu::filter::kind(&def.kind).and_then(|k| k.file) else {
            return;
        };
        let Some(path) = crate::file_dialog::new()
            .set_title(file.label)
            .add_filter(file.label, file.extensions)
            .pick_file()
        else {
            return;
        };
        let path = path.to_string_lossy().into_owned();
        self.update_video_filters(|f| {
            if let Some(x) = f.iter_mut().find(|x| x.id == id) {
                if !x.settings.is_object() {
                    x.settings = serde_json::json!({});
                }
                x.settings["file"] = serde_json::Value::from(path);
            }
        });
    }

    pub fn vfilter_code(&mut self, id: &str) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(source) = self.current_source(&snapshot) else {
            return;
        };
        let Some(def) = snapshot
            .source(source)
            .and_then(|s| s.filters.iter().find(|f| f.id == id))
        else {
            return;
        };
        let code = def
            .settings
            .get("code")
            .and_then(|c| c.as_str())
            .unwrap_or(estream_gpu::EXAMPLE_CUSTOM_FILTER)
            .to_owned();
        self.shader_target = ShaderTarget::Filter(source, id.to_owned());
        self.show_shader_dialog("Custom filter shader", FILTER_SHADER_HELP, code);
    }

    pub fn mixer_select(&mut self, id: &str) {
        let Some(source) = parse_id(id).map(SourceId) else {
            return;
        };
        // Prefer selecting the scene item that shows this source.
        let item = self.canvas_and_scene().and_then(|(snapshot, _, scene)| {
            let scene = snapshot.scene(scene?)?;
            let mut found = None;
            scene.walk(&mut |i| {
                if found.is_none() && i.source_id() == Some(source) {
                    found = Some(i.id);
                }
            });
            found
        });
        self.selection = item;
        self.selected_source = if item.is_none() { Some(source) } else { None };
        self.refresh();
    }

    pub fn mixer_fader(&mut self, id: &str, position: f32) {
        let Some(source) = parse_id(id).map(SourceId) else {
            return;
        };
        self.update_audio(source, |a| a.volume_db = fader_to_db(position));
    }

    /// The deck's microphone pill and `audio.mics.toggle`: mutes every microphone in the mix if
    /// any is on, otherwise unmutes them all, as one undo step.
    fn toggle_mics(&mut self) {
        let Some(engine) = &self.engine else { return };
        let snapshot = engine.snapshot();
        let mics: Vec<_> = self
            .mics
            .iter()
            .filter_map(|id| snapshot.source(*id))
            .collect();
        let muted: Vec<bool> = mics.iter().map(|s| s.audio.muted).collect();
        if mics.is_empty() {
            self.toast("There's no microphone in the mix".into(), false);
            return;
        }
        let mute = crate::deck_status::mics_mute_to(&muted);
        let commands = mics
            .iter()
            .filter(|s| s.audio.muted != mute)
            .map(|s| Command::UpdateSourceAudio {
                source: s.id,
                audio: AudioConfig {
                    muted: mute,
                    ..s.audio.clone()
                },
            })
            .collect();
        self.exec(Command::Batch { commands });
    }

    /// Clicking a lit CLIP marker clears it.
    pub fn mixer_clear_clip(&mut self, id: &str) {
        if let Some(source) = parse_id(id).map(SourceId) {
            self.clipped.remove(&source);
        }
    }

    /// Holding a Talk button: opens a push to talk source like its key ("" = every microphone
    /// with push to talk, for the Live deck). Not an edit, so nothing to undo.
    pub fn mixer_talk(&mut self, id: &str, down: bool) {
        use estream_engine::audio_engine::talk;
        let ids: Vec<SourceId> = if id.is_empty() {
            let Some(engine) = &self.engine else { return };
            let snapshot = engine.snapshot();
            self.mics
                .iter()
                .copied()
                .filter(|m| is_push_to_talk(&snapshot, *m))
                .collect()
        } else {
            parse_id(id).map(SourceId).into_iter().collect()
        };
        for source in ids {
            talk::set(source, talk::Holder::Button, down);
        }
    }

    pub fn mixer_mute(&mut self, id: &str) {
        let Some(source) = parse_id(id).map(SourceId) else {
            return;
        };
        self.update_audio(source, |a| a.muted = !a.muted);
    }

    /// Rebuilds mixer strips from the latest meters (called ~30 times per second).
    fn update_mixer(&mut self) {
        let Some(w) = self.window() else { return };
        let Some(engine) = &self.engine else { return };
        let meters = engine.audio_meters();
        let snapshot = engine.snapshot();
        let infos = engine.source_infos();
        let current = self.current_source(&snapshot);
        // The mixer shows the edited canvas's mix: what its streams and recordings carry.
        let canvas = self.canvas_of(&snapshot).map(|c| c.id);
        let heard = |id: SourceId| canvas.is_none_or(|c| meters.heard_on(id, c));
        if self.audio_doubles_at.elapsed() >= Duration::from_secs(1) {
            self.audio_doubles_at = Instant::now();
            self.audio_doubles = desktop_audio_doubles();
        }
        let now = Instant::now();
        let holds = &mut self.meter_holds;
        let clips = &mut self.clipped;
        let mut strip = |id: SourceId, reading: estream_engine::audio_engine::MeterReading| {
            let peak = [
                meter_position(reading.peak[0]),
                meter_position(reading.peak[1]),
            ];
            let hold = holds.entry(id).or_insert([(0.0, now); 2]);
            for ch in 0..2 {
                if peak[ch] >= hold[ch].0
                    || now.duration_since(hold[ch].1) > Duration::from_millis(1500)
                {
                    hold[ch] = (peak[ch], now);
                }
            }
            // A 0 dB peak lights the CLIP marker until it's clicked.
            if peak[0] >= 1.0 || peak[1] >= 1.0 {
                clips.insert(id);
            }
            MixerStrip {
                id: id_str(id),
                level_l: peak[0],
                level_r: peak[1],
                rms_l: meter_position(reading.rms[0]),
                rms_r: meter_position(reading.rms[1]),
                hold_l: hold[0].0,
                hold_r: hold[1].0,
                clipped: clips.contains(&id),
                ..Default::default()
            }
        };
        // While Desktop Audio leaves out a game, it captures what Clutch plays to the speakers.
        let echo = desktop_audio_busy_leaving_out()
            && meters.sources.iter().any(|(id, _)| {
                snapshot
                    .source(*id)
                    .is_some_and(|d| d.kind == "audio_output" && !d.audio.muted)
            });
        // Application audio sources on the same program in this mix.
        let app_of = |id: SourceId| {
            snapshot
                .source(id)
                .filter(|d| d.kind == "app_audio" && !d.audio.muted)
                .and_then(|d| d.settings.get("app")?.as_str())
                .filter(|a| !a.is_empty())
                .map(str::to_ascii_lowercase)
        };
        let apps: Vec<String> = meters
            .sources
            .iter()
            .filter(|(id, _)| heard(*id))
            .filter_map(|(id, _)| app_of(*id))
            .collect();
        let doubles = self.audio_doubles.clone();
        let strips: Vec<MixerStrip> = meters
            .sources
            .iter()
            .filter(|(id, _)| heard(*id))
            .filter_map(|(id, meter)| {
                let def = snapshot.source(*id)?;
                // A capture with "Capture audio" off has no fader.
                if def
                    .settings
                    .get("audio")
                    .and_then(serde_json::Value::as_bool)
                    == Some(false)
                {
                    return None;
                }
                let mut s = strip(*id, meter.read());
                s.name = def.name.clone().into();
                s.kind = def.kind.clone().into();
                s.volume_db = def.audio.volume_db;
                s.fader = db_to_fader(def.audio.volume_db);
                s.muted = def.audio.muted;
                s.global = def.audio.global;
                s.monitoring = def.audio.monitoring != Monitoring::Off;
                if let Some(p) = &def.audio.push_to_talk {
                    s.talk = match p.mode {
                        estream_project::TalkMode::Talk => 1,
                        estream_project::TalkMode::Mute => 2,
                    };
                    s.talk_open = estream_engine::audio_engine::talk::is_open(*id);
                    s.talk_key = p.key.clone().into();
                }
                s.selected = Some(*id) == current;
                s.problem = status_problem(infos.get(id)).into();
                if s.problem.is_empty() && s.monitoring && echo && def.kind != "audio_output" {
                    s.problem = DOUBLE_AUDIO.into();
                }
                if s.problem.is_empty()
                    && let Some(app) = app_of(*id)
                    && apps.iter().filter(|a| **a == app).count() > 1
                {
                    let shown = def.settings["app"].as_str().unwrap_or_default();
                    s.problem = format!(
                        "Another Application audio source also captures {}, so it's heard \
                         twice. Remove one, or use the same source in every scene.",
                        program_name(shown)
                    )
                    .into();
                }
                if s.problem.is_empty()
                    && def.kind == "audio_output"
                    && !def.audio.muted
                    && let Some((left_out, also)) = &doubles
                {
                    s.problem = desktop_doubles_text(left_out, also).into();
                }
                Some(s)
            })
            .collect();
        // The deck's microphone pill, and the hotkey of a macro that only toggles them.
        let mics: Vec<(SourceId, bool)> = meters
            .sources
            .iter()
            .filter(|(id, _)| heard(*id))
            .filter_map(|(id, _)| snapshot.source(*id))
            .filter(|d| d.kind == "audio_input")
            .map(|d| (d.id, d.audio.muted))
            .collect();
        let muted: Vec<bool> = mics.iter().map(|(_, m)| *m).collect();
        w.set_mic_state(crate::deck_status::mic_state(&muted));
        // Push to talk on the deck: 0 no microphone uses it, 1 closed, 2 open (heard).
        let talking: Vec<SourceId> = mics
            .iter()
            .filter(|(id, muted)| !muted && is_push_to_talk(&snapshot, *id))
            .map(|(id, _)| *id)
            .collect();
        w.set_mic_talk(if talking.is_empty() {
            0
        } else if talking
            .iter()
            .any(|id| estream_engine::audio_engine::talk::is_open(*id))
        {
            2
        } else {
            1
        });
        let mic_key = snapshot
            .automation
            .macros
            .iter()
            .filter(|m| m.enabled)
            .filter(|m| {
                matches!(m.steps.as_slice(), [estream_project::automation::Step::Action { id }] if id == "audio.mics.toggle")
            })
            .flat_map(|m| m.triggers.iter())
            .find_map(|t| match t {
                estream_project::automation::Trigger::Hotkey { chord } if !chord.is_empty() => {
                    Some(chord.to_string())
                }
                _ => None,
            })
            .unwrap_or_default();
        w.set_mic_hotkey(mic_key.into());
        self.mics = mics.into_iter().map(|(id, _)| id).collect();
        let master_meter = canvas.map_or(&meters.master, |c| meters.master_of(c));
        let mut master = strip(SourceId(uuid::Uuid::nil()), master_meter.read());
        master.name = "Master (track 1)".into();
        w.set_mixer_master(master);
        sync_model(&self.mixer_model, strips);
    }

    // ------------------------------------------------------------ source properties

    /// Rebuilds the generic property rows when the selected source or its settings change.
    fn refresh_props(&mut self, snapshot: &Project) {
        let source = self
            .current_source(snapshot)
            .and_then(|id| snapshot.source(id));
        let Some(source) = source else {
            self.props = None;
            self.props_model.set_vec(Vec::new());
            return;
        };
        // Bindings and the variables they show change the rows too.
        let key = (
            source.id,
            format!(
                "{}{}{}",
                source.settings,
                serde_json::to_string(&source.bindings).unwrap_or_default(),
                serde_json::to_string(&snapshot.variables).unwrap_or_default()
            ),
            self.props_generation,
        );
        if self.props.as_ref().is_some_and(|p| p.0 == key) {
            return;
        }
        if self.props.as_ref().is_none_or(|p| p.0.0 != source.id) {
            self.gradient_stop = 0;
        }
        let Some(schema) = self.engine.as_ref().and_then(|e| {
            e.registry()
                .get(&source.kind)
                .map(|t| t.schema(&source.settings))
        }) else {
            self.props = None;
            self.props_model.set_vec(Vec::new());
            return;
        };
        let settings = schema.with_defaults(&source.settings);
        let rows = schema
            .properties
            .iter()
            .filter(|p| schema.shown(p, &settings))
            .map(|p| {
                let mut row = prop_row(p, &settings[&p.key]);
                row.stop = self.gradient_stop as i32;
                bind_fields(&mut row, p, source, &snapshot.variables);
                // A text source's text fills `{placeholders}`: suggest names while typing.
                row.placeholders = source.kind == "text" && p.key == "text";
                row
            })
            .collect();
        sync_model(&self.props_model, rows);
        self.props = Some((key, schema));
        let inputs = source.kind == "browser"
            && source
                .settings
                .get("file")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .and_then(|f| {
                    estream_capture::media::page_fields::load(
                        &estream_capture::media::page_fields::resolve(f),
                    )
                })
                .and_then(Result::ok)
                .is_some_and(|m| m.fields.iter().any(|f| f.suggested().is_some()));
        if let Some(w) = self.window() {
            w.set_browser_inputs(inputs);
        }
    }

    fn prop(&self, key: &str) -> Option<estream_engine::Property> {
        self.props.as_ref()?.1.get(key).cloned()
    }

    pub fn prop_flag(&mut self, key: &str, value: bool) {
        self.set_setting(key, value.into());
    }

    pub fn prop_number(&mut self, key: &str, value: f32) {
        let value = match self.prop(key).map(|p| p.kind) {
            Some(PropKind::Int { min, max, .. }) => {
                serde_json::Value::from((value.round() as i64).clamp(min, max))
            }
            Some(PropKind::Float { min, max, .. }) => {
                serde_json::Value::from((value as f64).clamp(min, max))
            }
            _ => return,
        };
        self.set_setting(key, value);
    }

    pub fn prop_text(&mut self, key: &str, value: &str) {
        match self.prop(key).map(|p| p.kind) {
            Some(PropKind::Color) => match parse_hex_color(value) {
                Some(c) => self.set_setting(key, serde_json::to_value(c).unwrap_or_default()),
                None => self.toast("Use a color like #ff8800 or #ff880080".into(), true),
            },
            Some(_) => self.set_setting(key, value.into()),
            None => {}
        }
    }

    /// A suggested variable name was put in a text setting: its own undo step, not part of the
    /// typing around it.
    pub fn prop_pick_text(&mut self, key: &str, value: &str) {
        if let Some(engine) = &self.engine {
            engine.seal_history();
        }
        self.prop_text(key, value);
        if let Some(engine) = &self.engine {
            engine.seal_history();
        }
    }

    pub fn prop_color(&mut self, key: &str, color: slint::Color) {
        self.set_setting(
            key,
            serde_json::to_value(from_color(color)).unwrap_or_default(),
        );
    }

    // ------------------------------------------------------------ color picker

    /// What a swatch's target string names: `prop:<key>`, `stop:<key>:<index>`, `canvas-bg`
    /// or `stop:canvas-background:<index>` (Canvas settings).
    fn picker_target(&self, target: &str) -> Option<PickerTarget> {
        if target == "canvas-bg" {
            return Some(PickerTarget::CanvasBg);
        }
        if target == "fill" {
            return Some(PickerTarget::Fill(self.selection?));
        }
        // Make a short is modal, so a setting's swatch is one of its overlay's.
        if self.short_ui.is_open()
            && let Some(key) = target.strip_prefix("prop:")
        {
            return Some(PickerTarget::ShortOverlay(key.into()));
        }
        if let Some(id) = target.strip_prefix("var:") {
            return uuid::Uuid::parse_str(id)
                .ok()
                .map(|u| PickerTarget::Variable(estream_core::VariableId(u)));
        }
        if let Some(slot) = target.strip_prefix("avatar:") {
            return Some(PickerTarget::Character(slot.into()));
        }
        if let Some(which) = target.strip_prefix("mask:") {
            return Some(PickerTarget::Mask(self.selection?, which.into()));
        }
        let source = self
            .canvas_and_scene()
            .and_then(|(snapshot, _, _)| self.current_source(&snapshot));
        if let Some(rest) = target.strip_prefix("stop:") {
            let (key, index) = rest.rsplit_once(':')?;
            let index = index.parse().ok()?;
            if key == "canvas-background" {
                return Some(PickerTarget::CanvasStop(index));
            }
            if key == "item-fill" {
                return Some(PickerTarget::FillStop(self.selection?, index));
            }
            return Some(PickerTarget::Stop {
                source: source?,
                key: key.into(),
                index,
            });
        }
        Some(PickerTarget::Prop {
            source: source?,
            key: target.strip_prefix("prop:")?.into(),
        })
    }

    /// A swatch opens the picker. Every change until it closes is one undo step.
    pub fn picker_request(&mut self, target: &str, color: slint::Color, x: f32, y: f32) {
        self.picker_close();
        let Some(target) = self.picker_target(target) else {
            return;
        };
        let Some(w) = self.window() else { return };
        // Canvas settings only change when applied; everything else edits the project live.
        if !matches!(
            target,
            PickerTarget::CanvasBg
                | PickerTarget::CanvasStop(_)
                | PickerTarget::Variable(_)
                | PickerTarget::ShortOverlay(_)
                | PickerTarget::Character(_)
        ) && let Some(engine) = &self.engine
        {
            engine.hold_history();
        }
        let g = w.global::<ColorPicking>();
        g.set_alpha(!matches!(
            target,
            PickerTarget::CanvasBg | PickerTarget::Character(_)
        ));
        g.set_color(color);
        g.set_x(x);
        g.set_y(y);
        g.set_recent(ModelRc::new(VecModel::from(
            self.settings
                .recent_colors
                .iter()
                .filter_map(|h| parse_hex_color(h).map(to_color))
                .collect::<Vec<_>>(),
        )));
        g.set_screen(crate::screen_color::AVAILABLE);
        g.set_from_preview(false);
        g.set_open(true);
        self.picker = Some(Picker {
            target,
            start: from_color(color),
        });
    }

    /// The picker's color changed: apply it to the setting that opened it.
    pub fn picker_changed(&mut self, color: slint::Color) {
        let Some(target) = self.picker.as_ref().map(|p| p.target.clone()) else {
            return;
        };
        // A source's color follows that source only: selecting another one ends the session.
        if let PickerTarget::Prop { source, .. } | PickerTarget::Stop { source, .. } = &target {
            let current = self
                .canvas_and_scene()
                .and_then(|(snapshot, _, _)| self.current_source(&snapshot));
            if current != Some(*source) {
                self.picker_close();
                return;
            }
        }
        // An item's fill follows that item only.
        if let PickerTarget::Fill(item)
        | PickerTarget::FillStop(item, _)
        | PickerTarget::Mask(item, _) = &target
            && self.selection != Some(*item)
        {
            self.picker_close();
            return;
        }
        match target {
            PickerTarget::Prop { key, .. } => self.prop_color(&key, color),
            PickerTarget::Stop { key, index, .. } => self.prop_gradient_color(&key, index, color),
            PickerTarget::CanvasBg => self.canvas_background_color(color),
            PickerTarget::CanvasStop(i) => self.canvas_background_gradient_color(i, color),
            PickerTarget::Fill(_) => self.fill_color(color),
            PickerTarget::FillStop(_, i) => self.fill_gradient_color(i, color),
            PickerTarget::Mask(_, which) => self.mask_color(&which, color),
            PickerTarget::Variable(id) => self.var_color(id, color),
            PickerTarget::Character(slot) => self.characters_color(&slot, color),
            PickerTarget::ShortOverlay(key) => {
                self.short_text(&format!("overlay-text:{key}"), &hex(from_color(color)));
            }
        }
    }

    /// Closes the picker (Done, Esc, a click outside), ending its undo step and remembering
    /// the color.
    pub fn picker_close(&mut self) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        self.eyedropper_end(true);
        if let Some(w) = self.window() {
            let g = w.global::<ColorPicking>();
            g.set_open(false);
            g.set_from_preview(false);
            let last = from_color(g.get_color());
            if last != picker.start {
                self.remember_color(last);
            }
        }
        if let Some(engine) = &self.engine {
            engine.seal_history();
        }
    }

    fn remember_color(&mut self, color: Rgba8) {
        let h = hex(color);
        remember(&mut self.settings.recent_colors, h);
        self.settings.save(&self.paths.settings());
    }

    /// A click on the Preview while picking: the color of that pixel as shown.
    pub fn picker_preview_picked(&mut self, fx: f32, fy: f32) {
        self.eyedropper_end(false);
        let Some(w) = self.window() else { return };
        let g = w.global::<ColorPicking>();
        let Some(texture) = self.main_picture.as_ref().map(|p| p.texture()) else {
            return;
        };
        let x = (fx.clamp(0.0, 1.0) * texture.width() as f32) as u32;
        let y = (fy.clamp(0.0, 1.0) * texture.height() as f32) as u32;
        match estream_gpu::readback::read_pixel(&self.gpu, texture, x, y) {
            Ok([r, gr, b, _]) => {
                let a = if g.get_alpha() {
                    g.get_color().alpha()
                } else {
                    255
                };
                let color = slint::Color::from_argb_u8(a, r, gr, b);
                g.set_color(color);
                self.picker_changed(color);
            }
            Err(e) => self.toast(format!("Couldn't read the Preview: {e}"), true),
        }
    }

    /// The eyedropper button. With screen picking, the next click anywhere picks (Esc or a
    /// right click cancels); otherwise the next click on the Preview does. Clicking it again
    /// while picking cancels.
    pub fn picker_eyedropper(&mut self) {
        if self.picker.is_none() {
            return;
        }
        if self.eyedropper.is_some() {
            self.eyedropper_end(true);
            return;
        }
        let Some(w) = self.window() else { return };
        let g = w.global::<ColorPicking>();
        let screen = crate::screen_color::AVAILABLE && crate::screen_color::start();
        self.eyedropper = Some(Eyedropper {
            started: Instant::now(),
            polled: Instant::now() - Duration::from_secs(1),
            start: g.get_color(),
            screen,
        });
        // The Preview shows its magnifier (and, without screen picking, takes the click).
        g.set_from_preview(true);
    }

    /// Stops picking; `cancel` puts back the color from before the eyedropper was clicked.
    fn eyedropper_end(&mut self, cancel: bool) {
        let Some(e) = self.eyedropper.take() else {
            return;
        };
        if e.screen {
            crate::screen_color::stop();
        }
        if let Some(w) = self.window() {
            let g = w.global::<ColorPicking>();
            g.set_from_preview(false);
            if cancel {
                g.set_color(e.start);
            }
        }
    }

    /// While picking from the screen: show the color under the pointer, then take the click or
    /// cancel.
    fn screen_pick_tick(&mut self) {
        let Some(e) = &mut self.eyedropper else {
            return;
        };
        if !e.screen || e.polled.elapsed() < Duration::from_millis(30) {
            return;
        }
        e.polled = Instant::now();
        let timed_out = e.started.elapsed() > EYEDROPPER_LIMIT;
        let Some(w) = self.window() else { return };
        let g = w.global::<ColorPicking>();
        let with_alpha = |c: Rgba8| {
            let a = if g.get_alpha() {
                g.get_color().alpha()
            } else {
                255
            };
            to_color(Rgba8 { a, ..c })
        };
        match crate::screen_color::poll() {
            crate::screen_color::Pick::Picked(c) => {
                let color = with_alpha(c);
                self.eyedropper_end(false);
                g.set_color(color);
                self.picker_changed(color);
            }
            crate::screen_color::Pick::Cancelled => self.eyedropper_end(true),
            crate::screen_color::Pick::Waiting if timed_out => self.eyedropper_end(true),
            crate::screen_color::Pick::Waiting => {
                if let Some(c) = crate::screen_color::under_pointer() {
                    g.set_color(with_alpha(c));
                }
            }
        }
    }

    /// The current source's value for `key`, with the schema's default when it isn't set.
    fn prop_value(&self, key: &str) -> Option<serde_json::Value> {
        let (snapshot, _, _) = self.canvas_and_scene()?;
        let def = snapshot.source(self.current_source(&snapshot)?)?;
        let schema = &self.props.as_ref()?.1;
        Some(schema.with_defaults(&def.settings)[key].clone())
    }

    /// The gradient being edited in `key`.
    fn prop_paint(&self, key: &str) -> Option<estream_core::Paint> {
        if !matches!(self.prop(key)?.kind, PropKind::Gradient) {
            return None;
        }
        serde_json::from_value::<estream_core::Paint>(self.prop_value(key)?)
            .ok()
            .map(|p| p.normalized())
    }

    /// Gradient edits from the inspector (see [`edit_gradient`]).
    pub fn prop_gradient(&mut self, key: &str, action: &str, index: i32, value: f32) {
        let Some(mut paint) = self.prop_paint(key) else {
            return;
        };
        let mut stop = self.gradient_stop;
        match edit_gradient(&mut paint, &mut stop, action, index, value) {
            Ok(changed) => {
                self.gradient_stop = stop;
                if changed {
                    self.set_setting(key, serde_json::to_value(&paint).unwrap_or_default());
                } else {
                    self.props_generation += 1;
                    self.refresh();
                }
            }
            Err(e) => self.toast(e, true),
        }
    }

    pub fn prop_gradient_color(&mut self, key: &str, index: i32, color: slint::Color) {
        let Some(mut paint) = self.prop_paint(key) else {
            return;
        };
        self.gradient_stop = set_stop_color(&mut paint, index, from_color(color));
        self.set_setting(key, serde_json::to_value(&paint).unwrap_or_default());
    }

    pub fn prop_gradient_text(&mut self, key: &str, index: i32, text: &str) {
        match parse_hex_color(text) {
            Some(c) => self.prop_gradient_color(key, index, to_color(c)),
            None => self.toast("Use a color like #ff8800 or #ff880080".into(), true),
        }
    }

    pub fn prop_index(&mut self, key: &str, index: i32) {
        if let Some(PropKind::Select { options }) = self.prop(key).map(|p| p.kind)
            && let Some(option) = options.get(index.max(0) as usize)
        {
            self.set_setting(key, option.value.clone());
        }
    }

    /// The button of a path (file picker) or button property.
    pub fn prop_browse(&mut self, key: &str) {
        let filters = match self.prop(key).map(|p| p.kind) {
            Some(PropKind::Path { filters }) => filters,
            Some(PropKind::Button { .. }) if key == estream_capture::camera::POWER_BUTTON => {
                self.camera_switch("");
                return;
            }
            Some(PropKind::Button { .. }) if key == estream_capture::AVATAR_LIBRARY_BUTTON => {
                self.characters_open();
                return;
            }
            Some(PropKind::Button { .. }) => {
                let presses = self
                    .current_setting(key)
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                self.set_setting(key, (presses + 1).into());
                return;
            }
            _ => return,
        };
        let filters: Vec<&str> = filters.iter().map(String::as_str).collect();
        let mut dialog = crate::file_dialog::new().set_title("Choose a file");
        if !filters.is_empty() {
            dialog = dialog.add_filter("Supported files", &filters);
        }
        if let Some(path) = dialog.pick_file() {
            self.set_setting(key, path.to_string_lossy().into_owned().into());
        }
    }

    /// Re-enumerates devices/windows for the property dropdowns.
    pub fn prop_refresh(&mut self) {
        self.props_generation += 1;
        self.refresh();
    }

    // ------------------------------------------------------------ inspector

    // ------------------------------------------------------------ item fill

    /// Applies `change` to the selected item's fill (one undoable step per gesture).
    fn change_fill(&mut self, change: impl FnOnce(&mut ItemFill)) {
        let Some((_, item)) = self.selected() else {
            return;
        };
        let mut fill = item.fill.clone();
        change(&mut fill);
        if fill != item.fill {
            self.update_selected(ItemPatch {
                fill: Some(fill),
                ..Default::default()
            });
        }
    }

    /// None (0), Frosted (1), Color (2) or Gradient (3). Color and Gradient start from each
    /// other's colors.
    fn fill_kind(&mut self, kind: i32) {
        use estream_core::Paint;
        self.fill_stop = 0;
        self.change_fill(|fill| {
            let color = match fill {
                ItemFill::Paint { paint } => paint.first_color(),
                _ => Rgba8::new(20, 22, 28, 255),
            };
            *fill = match kind {
                1 if matches!(fill, ItemFill::Frosted { .. }) => fill.clone(),
                1 => ItemFill::FROSTED,
                2 => ItemFill::Paint {
                    paint: Paint::solid(color),
                },
                3 => match fill {
                    ItemFill::Paint { paint } if paint.is_gradient() => fill.clone(),
                    _ => ItemFill::Paint {
                        paint: Paint::Linear {
                            angle: 180.0,
                            stops: vec![
                                estream_core::GradientStop::new(color, 0.0),
                                estream_core::GradientStop::new(
                                    Rgba8::new(108, 140, 255, 255),
                                    1.0,
                                ),
                            ],
                        },
                    },
                },
                _ => ItemFill::None,
            };
        });
    }

    /// Frosted sliders: "blur", "dim" (0..1) and "saturation" (0..2).
    fn fill_edit(&mut self, field: &str, value: f32) {
        self.change_fill(|fill| {
            if let ItemFill::Frosted {
                blur,
                dim,
                saturation,
            } = fill
            {
                match field {
                    "blur" => *blur = value.clamp(0.0, 1.0),
                    "dim" => *dim = value.clamp(0.0, 1.0),
                    "saturation" => *saturation = value.clamp(0.0, 2.0),
                    _ => {}
                }
            }
        });
    }

    /// The solid fill color (Color).
    pub fn fill_color(&mut self, color: slint::Color) {
        self.change_fill(|fill| {
            *fill = ItemFill::Paint {
                paint: estream_core::Paint::solid(from_color(color)),
            }
        });
    }

    /// Gradient fill edits (see [`edit_gradient`]).
    pub fn fill_gradient(&mut self, action: &str, index: i32, value: f32) {
        let Some((_, item)) = self.selected() else {
            return;
        };
        let ItemFill::Paint { mut paint } = item.fill.clone() else {
            return;
        };
        let mut stop = self.fill_stop;
        match edit_gradient(&mut paint, &mut stop, action, index, value) {
            Ok(changed) => {
                self.fill_stop = stop;
                if changed {
                    self.change_fill(|fill| *fill = ItemFill::Paint { paint });
                } else {
                    self.refresh();
                }
            }
            Err(e) => self.toast(e, true),
        }
    }

    pub fn fill_gradient_color(&mut self, index: i32, color: slint::Color) {
        let Some((_, item)) = self.selected() else {
            return;
        };
        let ItemFill::Paint { mut paint } = item.fill.clone() else {
            return;
        };
        self.fill_stop = set_stop_color(&mut paint, index, from_color(color));
        self.change_fill(|fill| *fill = ItemFill::Paint { paint });
    }

    pub fn fill_gradient_text(&mut self, index: i32, text: &str) {
        match parse_hex_color(text) {
            Some(c) => self.fill_gradient_color(index, to_color(c)),
            None => self.toast("Use a color like #ff8800 or #ff880080".into(), true),
        }
    }

    pub fn inspect_edit(&mut self, field: &str, value: f32) {
        if let Some(field) = field.strip_prefix("anim.") {
            self.animation_set(field, value);
            return;
        }
        if let Some(field) = field.strip_prefix("mask-") {
            self.mask_edit_field(field, value);
            return;
        }
        if let Some(field) = field.strip_prefix("fill-") {
            self.fill_edit(field, value);
            return;
        }
        let Some((scene, item)) = self.selected() else {
            return;
        };
        let geom = self.geoms.iter().find(|g| g.id == item.id).cloned();
        let mut t = item.transform;
        let mut crop = item.crop;
        let mut patch = ItemPatch::default();
        match field {
            "x" => t.position.x = value,
            "y" => t.position.y = value,
            "rotation" => t.rotation = value,
            "w" | "h" => {
                let Some(g) = geom else { return };
                let mut size = g.box_size;
                if field == "w" {
                    size.x = value.max(1.0);
                } else {
                    size.y = value.max(1.0);
                }
                match t.bounds_mode {
                    BoundsMode::None if g.content.x > 0.0 && g.content.y > 0.0 => {
                        t.scale = size / g.content
                    }
                    BoundsMode::None => return,
                    _ => t.bounds = size,
                }
            }
            "opacity" => {
                self.update_selected(ItemPatch {
                    opacity: Some(value.clamp(0.0, 1.0)),
                    ..Default::default()
                });
                return;
            }
            "crop-l" | "crop-r" | "crop-t" | "crop-b" => {
                let v = value.max(0.0).round() as u32;
                match field {
                    "crop-l" => crop.left = v,
                    "crop-r" => crop.right = v,
                    "crop-t" => crop.top = v,
                    _ => crop.bottom = v,
                }
                patch.crop = Some(crop);
                self.exec(Command::UpdateItem {
                    scene,
                    item: item.id,
                    patch,
                });
                return;
            }
            _ => return,
        }
        patch.transform = Some(t);
        self.exec(Command::UpdateItem {
            scene,
            item: item.id,
            patch,
        });
    }

    pub fn inspect_text(&mut self, field: &str, value: &str) {
        if field == "fill-hex" {
            match parse_hex_color(value) {
                Some(c) => self.fill_color(to_color(c)),
                None => self.toast("Use a color like #ff8800 or #ff880080".into(), true),
            }
            return;
        }
        let name = value.trim();
        if field != "name" || name.is_empty() {
            return;
        }
        let Some((_, item)) = self.selected() else {
            // A source picked in the mixer (no item in this scene).
            if let Some(source) = self.selected_source {
                self.exec(Command::RenameSource {
                    source,
                    name: name.into(),
                });
            }
            return;
        };
        match item.source_id() {
            Some(source) => {
                self.exec(Command::RenameSource {
                    source,
                    name: name.into(),
                });
            }
            None => self.update_selected(ItemPatch {
                name: Some(Some(name.into())),
                ..Default::default()
            }),
        }
    }

    /// Sets one key of the selected source's settings.
    /// A setting of the source shown in the properties panel.
    fn current_setting(&self, key: &str) -> Option<serde_json::Value> {
        let (snapshot, _, _) = self.canvas_and_scene()?;
        let source = self.current_source(&snapshot)?;
        snapshot.source(source)?.settings.get(key).cloned()
    }

    fn set_setting(&mut self, key: &str, value: serde_json::Value) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(source) = self.current_source(&snapshot) else {
            return;
        };
        let Some(def) = snapshot.source(source) else {
            return;
        };
        let mut settings = if def.settings.is_object() {
            def.settings.clone()
        } else {
            serde_json::json!({})
        };
        if settings.get(key) == Some(&value) {
            return;
        }
        settings[key] = value;
        if def.kind == crate::camera::KIND && key == "device" {
            crate::camera::join(&snapshot, &mut settings);
        }
        let has_avatar = estream_capture::camera::has_avatar;
        if def.kind == "camera" && has_avatar(&def.settings) && !has_avatar(&settings) {
            let pending = crate::avatar::Pending::Settings(source, settings.clone());
            if self.asks_on_air(source, &def.name, false, pending) {
                return;
            }
        }
        self.exec(Command::SetSourceSettings { source, settings });
    }

    /// While viewers, a recording or a call would see it, asks before the camera `name` loses its
    /// avatar, or before it goes on again (`turns_on`). `true`: asked, so don't do it yet.
    fn asks_on_air(
        &mut self,
        camera: SourceId,
        name: &str,
        turns_on: bool,
        pending: crate::avatar::Pending,
    ) -> bool {
        let on_air = self.stream.is_some()
            || self.recording.is_some()
            || self.vcam.is_some()
            || self.records_source(camera);
        if !on_air {
            return false;
        }
        let Some(w) = self.window() else { return false };
        w.set_uncover_name(name.into());
        w.set_uncover_turns_on(turns_on);
        w.set_uncover_open(true);
        self.pending_uncover = Some(pending);
        true
    }

    /// "Show your real face?" or "Turn the camera on?": `show` does what was held back, otherwise
    /// it's dropped.
    pub fn uncover_answer(&mut self, show: bool) {
        if let Some(w) = self.window() {
            w.set_uncover_open(false);
        }
        match self.pending_uncover.take().filter(|_| show) {
            Some(crate::avatar::Pending::Settings(source, settings)) => {
                self.exec(Command::SetSourceSettings { source, settings });
            }
            Some(crate::avatar::Pending::Undo) => self.step_history(false),
            Some(crate::avatar::Pending::Redo) => self.step_history(true),
            None => {}
        }
    }

    /// Undo or redo from inside the app. Asks first if that would turn an avatar off or a
    /// camera on while on air.
    fn undo_or_redo(&mut self, redo: bool) {
        let shown = self.engine.as_ref().and_then(|e| {
            let (now, next) = (e.snapshot(), e.peek_history(redo).ok()??);
            let uncovered = crate::avatar::uncovered(&now, &next).map(|c| (c, false));
            uncovered.or_else(|| crate::camera::turned_on(&now, &next).map(|c| (c, true)))
        });
        if let Some(((camera, name), turns_on)) = shown {
            let pending = if redo {
                crate::avatar::Pending::Redo
            } else {
                crate::avatar::Pending::Undo
            };
            if self.asks_on_air(camera, &name, turns_on, pending) {
                return;
            }
        }
        self.step_history(redo);
    }

    fn step_history(&mut self, redo: bool) {
        let Some(engine) = &self.engine else { return };
        let (done, nothing) = if redo {
            (engine.redo(), "Nothing to redo")
        } else {
            (engine.undo(), "Nothing to undo")
        };
        match done {
            Ok(true) => self.refresh(),
            Ok(false) => self.toast(nothing.into(), false),
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    /// Says it when a source starts to show an avatar's camera without one.
    fn check_bare_twins(&mut self, project: &estream_project::Project) {
        let twins = crate::avatar::bare_twins(project);
        if twins == self.bare_twins {
            return;
        }
        let new = twins.iter().find(|t| !self.bare_twins.contains(t));
        let warning = new.map(crate::avatar::twin_warning);
        self.bare_twins = twins;
        if let Some(warning) = warning {
            self.toast(warning, true);
        }
    }

    pub fn inspect_color(&mut self, color: slint::Color) {
        self.set_setting(
            "color",
            serde_json::to_value(from_color(color)).unwrap_or_default(),
        );
    }

    pub fn inspect_option(&mut self, field: &str, index: i32) {
        if let Some(field) = field.strip_prefix("anim.") {
            self.animation_set(field, index as f32);
            return;
        }
        if let Some(field) = field.strip_prefix("mask-") {
            self.mask_option(field, index);
            return;
        }
        if field == "fill" {
            self.fill_kind(index);
            return;
        }
        let Some((_, item)) = self.selected() else {
            return;
        };
        let index = index.max(0) as usize;
        match field {
            "blend" => {
                let blend = BLEND_MODES.get(index).copied().unwrap_or_default();
                self.update_selected(ItemPatch {
                    blend: Some(blend),
                    ..Default::default()
                });
            }
            "size-mode" => {
                let mode = SIZE_MODES.get(index).copied().unwrap_or_default();
                let Some(g) = self.geoms.iter().find(|g| g.id == item.id).cloned() else {
                    return;
                };
                let mut t = item.transform;
                if mode == t.bounds_mode {
                    return;
                }
                if t.bounds_mode == BoundsMode::None {
                    // Keep the current on-screen box as the bounding box.
                    t.bounds = g.box_size;
                } else if mode == BoundsMode::None && g.content.x > 0.0 && g.content.y > 0.0 {
                    // Keep the content's current rendered size.
                    let rendered = t
                        .layout(
                            item.crop,
                            estream_core::Size::new(g.source_size.x, g.source_size.y),
                        )
                        .size;
                    t.scale = rendered / g.content;
                }
                t.bounds_mode = mode;
                self.update_selected(ItemPatch {
                    transform: Some(t),
                    ..Default::default()
                });
            }
            _ => {}
        }
    }

    pub fn inspect_toggle(&mut self, field: &str, value: bool) {
        if let Some(field) = field.strip_prefix("anim.") {
            self.animation_set(field, if value { 1.0 } else { 0.0 });
            return;
        }
        if let Some(field) = field.strip_prefix("mask-") {
            self.mask_toggle(field, value);
            return;
        }
        match field {
            "visible" => self.update_selected(ItemPatch {
                visible: Some(value),
                ..Default::default()
            }),
            "locked" => self.update_selected(ItemPatch {
                locked: Some(value),
                ..Default::default()
            }),
            _ => {}
        }
    }

    pub fn commit(&mut self) {
        if let Some(engine) = &self.engine {
            engine.seal_history();
        }
    }

    // ------------------------------------------------------------ preview

    pub fn pointer(&mut self, kind: &str, x: f32, y: f32, px: f32, mods: Modifiers) {
        let p = Vec2::new(x, y);
        if self.mask_pointer(kind, p, px, mods) {
            return;
        }
        // Interactive browser sources take the pointer, unless Alt is held (Alt edits them).
        if self.web_pointer(kind, p, mods) {
            return;
        }
        match kind {
            "down" => self.pointer_down(p, px),
            "move" => self.pointer_move(p, px, mods),
            "up" if self.drag.take().is_some() => {
                self.commit();
                self.guides_model.set_vec(Vec::new());
            }
            _ => {}
        }
    }

    /// Where canvas point `p` lands on item `item`'s page, if it's an interactive browser
    /// source: the page id, the page point and whether it's on the page.
    fn web_point(&self, item: ItemId, p: Vec2) -> Option<(String, Vec2, bool)> {
        let (snapshot, _, scene) = self.canvas_and_scene()?;
        let scene_item = snapshot.scene(scene?)?.find_item(item)?;
        let source = scene_item.source_id()?;
        let def = snapshot.source(source)?;
        let interactive = def
            .settings
            .get("interactive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if def.kind != "browser" || !interactive {
            return None;
        }
        let g = self.geoms.iter().find(|g| g.id == item)?;
        let size = estream_core::Size::new(g.source_size.x, g.source_size.y);
        let (at, inside) =
            interact::source_point(g.parent, &scene_item.transform, scene_item.crop, size, p)?;
        Some((source.to_string(), at, inside))
    }

    /// The interactive browser source on top at `p`: its item, page id and page point.
    fn web_target(&self, p: Vec2) -> Option<(ItemId, String, Vec2)> {
        let top = self
            .geoms
            .iter()
            .rev()
            .filter(|g| g.visible && !g.is_group)
            .find(|g| g.contains(p))?;
        let (page, at, inside) = self.web_point(top.id, p)?;
        inside.then_some((top.id, page, at))
    }

    /// Gives the keyboard back to the studio.
    fn web_blur(&mut self) {
        if let Some(page) = self.web_focus.take() {
            estream_capture::media::browser::host().focus(&page, false);
        }
    }

    /// Sends the pointer to an interactive browser source when it's over one, or while a press
    /// on one is held. Returns true if the page took it.
    fn web_pointer(&mut self, kind: &str, p: Vec2, mods: Modifiers) -> bool {
        use crate::chat::send_pointer;
        // A held press keeps going to its page, even outside it (text selection, sliders).
        if let Some((item, page)) = self.web_press.clone() {
            let at = self.web_point(item, p).map_or(p, |(_, at, _)| at);
            match kind {
                "up" => {
                    self.web_press = None;
                    send_pointer(&page, false, "up", at.x, at.y, 0, 0.0, 0.0);
                }
                "move" => send_pointer(&page, true, "move", at.x, at.y, 0, 0.0, 0.0),
                _ => {}
            }
            return true;
        }
        let target = if mods.alt || self.drag.is_some() {
            None
        } else {
            self.web_target(p)
        };
        let over = target.as_ref().map(|(_, page, _)| page.clone());
        if self.web_hover != over {
            if let Some(old) = self.web_hover.take() {
                send_pointer(&old, false, "leave", 0.0, 0.0, 0, 0.0, 0.0);
            }
            self.web_hover = over;
        }
        let Some((item, page, at)) = target else {
            if kind == "down" {
                self.web_blur();
            }
            return false;
        };
        match kind {
            "down" => {
                if self.web_focus.as_deref() != Some(page.as_str()) {
                    self.web_blur();
                    estream_capture::media::browser::host().focus(&page, true);
                    self.web_focus = Some(page.clone());
                }
                send_pointer(&page, true, "down", at.x, at.y, 0, 0.0, 0.0);
                self.web_press = Some((item, page));
            }
            "move" => {
                send_pointer(&page, false, "move", at.x, at.y, 0, 0.0, 0.0);
                self.hover = None;
                if let Some(w) = self.window() {
                    w.set_cursor("default".into());
                    w.set_hover_box(self.hover_box());
                }
            }
            _ => {}
        }
        true
    }

    /// The wheel over the preview: scrolls an interactive page under the pointer. Returns true
    /// if a page took it (otherwise the preview pans).
    pub fn preview_wheel(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> bool {
        let Some((_, page, at)) = self.web_target(Vec2::new(x, y)) else {
            return false;
        };
        crate::chat::send_pointer(&page, false, "wheel", at.x, at.y, 0, dx, dy);
        true
    }

    fn pointer_down(&mut self, p: Vec2, px: f32) {
        self.selected_source = None;
        let Some((snapshot, _, Some(scene_id))) = self.canvas_and_scene() else {
            return;
        };
        let Some(scene) = snapshot.scene(scene_id) else {
            return;
        };
        let Some(canvas) = self.canvas_of(&snapshot) else {
            return;
        };
        let canvas_size = Vec2::new(canvas.width as f32, canvas.height as f32);

        let current = self
            .selection
            .and_then(|id| self.geoms.iter().find(|g| g.id == id));
        let handle = current.and_then(|g| interact::handle_at(g, p, px));
        let (target, kind) = match (current, handle) {
            (Some(g), Some(Handle::Resize { fx, fy })) => (g.id, DragKind::Resize { fx, fy }),
            (Some(g), Some(Handle::Rotate)) => (g.id, DragKind::Rotate),
            _ => match interact::hit_test(&self.geoms, p, self.selection) {
                Some(id) => (id, DragKind::Move),
                None => {
                    self.selection = None;
                    self.refresh();
                    return;
                }
            },
        };
        self.selection = Some(target);
        let Some(item) = scene.find_item(target) else {
            return;
        };
        let Some(geom) = self.geoms.iter().find(|g| g.id == target) else {
            return;
        };
        if !item.locked {
            let others = self
                .geoms
                .iter()
                .filter(|g| g.visible && !geom.path.contains(&g.id) && !g.path.contains(&geom.id))
                .map(|g| g.aabb)
                .collect::<Vec<_>>();
            self.drag = Some(Drag::new(
                kind,
                geom,
                item.transform,
                item.crop,
                p,
                canvas_size,
                others.into_iter(),
            ));
        }
        self.refresh();
    }

    fn pointer_move(&mut self, p: Vec2, px: f32, mods: Modifiers) {
        let Some(w) = self.window() else { return };
        if let Some(drag) = &self.drag {
            let result = drag.update(p, mods, px, self.settings.snapping);
            let item_id = drag.item;
            self.guides_model.set_vec(
                result
                    .guides
                    .iter()
                    .map(|g| Guide {
                        vertical: g.vertical,
                        pos: g.pos,
                    })
                    .collect::<Vec<_>>(),
            );
            if let Some((scene, item)) = self.selected().filter(|(_, i)| i.id == item_id) {
                let mut patch = ItemPatch::default();
                if result.transform != item.transform {
                    patch.transform = Some(result.transform);
                }
                if result.crop != item.crop {
                    patch.crop = Some(result.crop);
                }
                if patch != ItemPatch::default() {
                    self.exec(Command::UpdateItem {
                        scene,
                        item: item_id,
                        patch,
                    });
                }
            }
            return;
        }

        // Hover feedback.
        let current = self
            .selection
            .and_then(|id| self.geoms.iter().find(|g| g.id == id));
        let cursor = match current.and_then(|g| interact::handle_at(g, p, px)) {
            Some(Handle::Rotate) => "rotate",
            Some(Handle::Resize { fx, fy }) => match (fx, fy) {
                (0, 0) | (2, 2) => "nwse",
                (2, 0) | (0, 2) => "nesw",
                (1, _) => "ns",
                _ => "ew",
            },
            None => match interact::hit_test(&self.geoms, p, self.selection) {
                Some(id) if Some(id) == self.selection => "move",
                Some(_) => "pointer",
                None => "default",
            },
        };
        w.set_cursor(cursor.into());
        self.hover = interact::hit_test(&self.geoms, p, self.selection);
        w.set_hover_box(self.hover_box());
    }

    fn nudge(&mut self, delta: Vec2) {
        if let Some((scene, item)) = self.selected() {
            if item.locked {
                return;
            }
            let mut t = item.transform;
            t.position += delta;
            self.exec(Command::UpdateItem {
                scene,
                item: item.id,
                patch: ItemPatch {
                    transform: Some(t),
                    ..Default::default()
                },
            });
        }
    }

    // ------------------------------------------------------------ keys & actions

    /// Handles a key press that no focused widget consumed. Returns true if used.
    pub fn key(&mut self, text: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        // An interactive browser source that was clicked has the keyboard; Escape gives it back.
        if let Some(page) = self.web_focus.clone() {
            if text == slint::SharedString::from(slint::platform::Key::Escape).as_str() {
                self.web_blur();
            } else {
                crate::chat::send_key(&page, text, true, ctrl, shift, alt);
                crate::chat::send_key(&page, text, false, ctrl, shift, alt);
            }
            return true;
        }
        if self.mask_key(text, ctrl, alt) {
            return true;
        }
        // Without system-wide hotkeys, macro and clip hotkeys work while Clutch is in front.
        if let Some(chord) =
            estream_automation::hotkeys::chord_from_slint(text, ctrl, alt, shift, false)
        {
            let mut hit = self.clipper.press_in_app(&chord);
            if let Some(runner) = &mut self.runner
                && runner.hotkey_reach() == estream_automation::hotkeys::Reach::InApp
            {
                hit |= runner.press(&chord, std::time::Instant::now());
            }
            if hit {
                return true;
            }
        }
        let Some(key) = key_from_text(text) else {
            return false;
        };
        if !ctrl && !alt && self.selection.is_some() {
            let step = if shift { 10.0 } else { 1.0 };
            let delta = match key {
                Key::Up => Some(Vec2::new(0.0, -step)),
                Key::Down => Some(Vec2::new(0.0, step)),
                Key::Left => Some(Vec2::new(-step, 0.0)),
                Key::Right => Some(Vec2::new(step, 0.0)),
                _ => None,
            };
            if let Some(d) = delta {
                self.nudge(d);
                return true;
            }
        }
        match actions::for_key(key, ctrl, shift, alt) {
            Some(action) => {
                let before = std::mem::replace(&mut self.origin, crate::confirm::Origin::Key);
                self.run(action);
                self.origin = before;
                true
            }
            None => false,
        }
    }

    /// Runs an action for a button (`Button`) or the palette (`Key`), so stopping an output
    /// asks for the second step.
    pub fn run_from(&mut self, id: &str, origin: crate::confirm::Origin) {
        let before = std::mem::replace(&mut self.origin, origin);
        self.run_id(id);
        self.origin = before;
    }

    pub fn run_id(&mut self, id: &str) {
        if id == "update-restart" {
            self.update_restart();
        } else if id == "about" {
            self.refresh_settings_form();
            if let Some(w) = self.window() {
                w.set_settings_page(8);
                w.set_settings_open(true);
            }
        } else if let Some(scene) = id.strip_prefix("scene:") {
            self.scene_activate(scene);
        } else if let Some(item) = id.strip_prefix("item:") {
            self.layer_select(item);
        } else if let Some(action) = id.strip_prefix("mask.") {
            self.mask_action(action);
        } else if let Some(action) = actions::by_id(id) {
            self.run(action);
        }
    }

    pub fn run(&mut self, action: Action) {
        let Some(w) = self.window() else { return };
        if self.engine.is_none()
            && !matches!(
                action,
                Action::ThemeDark
                    | Action::ThemeLight
                    | Action::ThemeSystem
                    | Action::ZoomIn
                    | Action::ZoomOut
                    | Action::ZoomReset
            )
        {
            return;
        }
        let canvas_size = self
            .canvas_and_scene()
            .and_then(|(s, id, _)| {
                // The canvas being edited, not the first one: quick placements on a vertical
                // canvas must use its own size.
                s.canvases
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| Vec2::new(c.width as f32, c.height as f32))
            })
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        match action {
            Action::CommandPalette => {
                w.set_palette_query("".into());
                w.set_palette_current(0);
                self.palette_filter("");
                w.set_palette_open(true);
            }
            Action::Undo => self.undo_or_redo(false),
            Action::Redo => self.undo_or_redo(true),
            Action::Save => {
                if let Some(engine) = &self.engine {
                    match engine.save() {
                        Ok(path) => {
                            self.dirty = false;
                            self.refresh();
                            self.toast(
                                format!(
                                    "Saved {}",
                                    path.file_name().unwrap_or_default().to_string_lossy()
                                ),
                                false,
                            );
                        }
                        Err(e) => self.toast(format!("Save failed: {e}"), true),
                    }
                }
            }
            Action::AddScene => self.scene_add(),
            Action::AddTemplate => self.template_act("open-add", 0),
            Action::CopyTemplatePages => self.copy_template_pages(),
            Action::DuplicateScene | Action::RemoveScene | Action::RenameScene => {
                let Some((_, _, Some(scene))) = self.canvas_and_scene() else {
                    return;
                };
                let id = scene.to_string();
                match action {
                    Action::DuplicateScene => self.scene_duplicate(&id),
                    Action::RemoveScene => self.scene_remove(&id),
                    _ => w.set_renaming_scene(id.into()),
                }
            }
            Action::AddSource => w.set_add_source_open(true),
            Action::AddColorSource => self.add_source("color"),
            Action::AddTestPattern => self.add_source("test_pattern"),
            Action::RemoveSelected => self.remove_selected(),
            Action::DuplicateSelected => self.duplicate_selected(),
            Action::CopySelected => {
                if let Some((_, item)) = self.selected() {
                    self.clipboard = Some(item);
                    self.toast("Copied".into(), false);
                }
            }
            Action::PasteItem => self.paste(),
            Action::ToggleVisibility | Action::ToggleLock => {
                if let Some(id) = self.selection {
                    self.layer_toggle(&id.to_string(), action == Action::ToggleLock);
                }
            }
            Action::MoveUp | Action::MoveDown => self.move_selected(action == Action::MoveUp),
            Action::GroupSelected => self.group_selected(),
            Action::EditMask => self.mask_action("toggle-edit"),
            Action::FitToCanvas
            | Action::StretchToCanvas
            | Action::CenterOnCanvas
            | Action::ResetTransform
            | Action::CornerTopLeft
            | Action::CornerTopRight
            | Action::CornerBottomLeft
            | Action::CornerBottomRight => {
                let Some((_, item)) = self.selected() else {
                    self.toast("Select a source first".into(), false);
                    return;
                };
                let transform = match action {
                    Action::FitToCanvas => interact::fit_to_canvas(canvas_size),
                    Action::StretchToCanvas => interact::stretch_to_canvas(canvas_size),
                    Action::CenterOnCanvas => {
                        let Some(g) = self.geoms.iter().find(|g| g.id == item.id) else {
                            return;
                        };
                        interact::centered(g, item.transform, canvas_size)
                    }
                    Action::CornerTopLeft => interact::in_corner(canvas_size, Corner::TopLeft),
                    Action::CornerTopRight => interact::in_corner(canvas_size, Corner::TopRight),
                    Action::CornerBottomLeft => {
                        interact::in_corner(canvas_size, Corner::BottomLeft)
                    }
                    Action::CornerBottomRight => {
                        interact::in_corner(canvas_size, Corner::BottomRight)
                    }
                    _ => estream_core::ItemTransform::default(),
                };
                self.update_selected(ItemPatch {
                    transform: Some(transform),
                    ..Default::default()
                });
            }
            Action::ZoomFit => w.invoke_zoom_fit(),
            Action::Zoom100 => w.invoke_zoom_actual(),
            Action::ToggleSnapping => {
                self.settings.snapping = !self.settings.snapping;
                let state = if self.settings.snapping { "on" } else { "off" };
                self.toast(format!("Snapping {state}"), false);
            }
            Action::ThemeDark => self.set_theme(ThemeMode::Dark),
            Action::ThemeLight => self.set_theme(ThemeMode::Light),
            Action::ThemeSystem => self.set_theme(ThemeMode::System),
            Action::ZoomIn => self.zoom_step(Some(true)),
            Action::ZoomOut => self.zoom_step(Some(false)),
            Action::ZoomReset => self.zoom_step(None),
            Action::TakeTour => self.tour_start(),
            Action::ResetLayout => {
                self.apply_layout(PanelLayout::default());
                w.invoke_zoom_fit();
            }
            Action::Deselect => {
                self.selection = None;
                self.selected_source = None;
                self.refresh();
            }
            Action::ToggleRecording if self.recording.is_some() => {
                self.request_stop_recording(self.origin)
            }
            Action::ToggleRecording => self.toggle_recording(),
            Action::ToggleReplay => self.toggle_replay(),
            Action::ToggleStream if self.stream.is_some() => self.request_end_stream(self.origin),
            Action::ToggleStream => self.start_checked(PendingStart::Toggle, self.origin),
            Action::ToggleStudio => self.toggle_studio(),
            Action::ToggleVirtualCamera => self.toggle_vcam(),
            Action::TransitionGo => self.studio_go("go"),
            Action::TransitionCut => self.studio_go("cut"),
            Action::TransitionShader => self.open_shader_editor(),
            Action::SaveReplay => self.save_replay(),
            Action::RevealOutput => self.reveal_output(),
            Action::OpenAutomation => self.open_automation(),
            Action::ToggleSoundboard => {
                if let Some(w) = self.window() {
                    w.set_board_open(!w.get_board_open());
                }
            }
            Action::ToggleVariables => {
                if let Some(w) = self.window() {
                    w.set_variables_open(!w.get_variables_open());
                }
                self.sync_variables(true);
            }
            Action::EditSoundboard => self.open_board_editor(),
            Action::StopSounds => self.stop_all_pads(),
            Action::ToggleMics => self.toggle_mics(),
            Action::SceneHotkeys => self.scene_hotkey_macros(),
            Action::OpenStats => self.open_stats(),
            Action::OpenClips => self.open_clips(),
            Action::OpenMontages => self.open_montages(false),
            Action::ToggleClipMode => {
                self.settings.clips.mode = !self.settings.clips.mode;
                self.settings.save(&self.paths.settings());
                self.toast(
                    if self.settings.clips.mode {
                        "Clip mode on: the replay buffer runs while you play".into()
                    } else {
                        "Clip mode off".into()
                    },
                    false,
                );
                self.refresh_settings_form();
            }
            Action::GoLiveSetup => self.open_golive(),
            Action::ImportObs => self.open_obs_import(),
            Action::EditStreamDetails => self.edit_details(),
            Action::ShareStream => self.open_share(),
            Action::OpenSettings => {
                self.refresh_settings_form();
                w.set_settings_open(true);
            }
        }
    }

    fn remove_selected(&mut self) {
        let Some((scene, item)) = self.selected() else {
            // A sound picked in the mixer that isn't placed in the edited scene.
            if self.selection.is_none()
                && let Some(source) = self.selected_source
            {
                self.remove_sound(source);
            }
            return;
        };
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        if self.exec(remove_item_command(&snapshot, scene, &item)) {
            self.selection = None;
            self.refresh();
            self.toast("Deleted — Ctrl+Z to undo".into(), false);
        }
    }

    /// Remove on a mixer strip or knob.
    pub fn mixer_remove(&mut self, id: &str) {
        if let Some(source) = parse_id(id).map(SourceId) {
            self.remove_sound(source);
        }
    }

    /// "Remove source" in the sound settings panel.
    pub fn audio_remove(&mut self) {
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        if let Some(source) = self.current_source(&snapshot) {
            self.remove_sound(source);
        }
    }

    /// Takes a sound out of the edited canvas's mix (undoable). A source heard in all scenes is
    /// removed; one placed in a scene leaves the edited scene (or, failing that, the canvas's
    /// program scene), the same as deleting it in the source list.
    fn remove_sound(&mut self, source: SourceId) {
        let Some((snapshot, canvas, edit)) = self.canvas_and_scene() else {
            return;
        };
        let Some(def) = snapshot.source(source) else {
            return;
        };
        let name = def.name.clone();
        let command = if def.audio.global {
            Command::RemoveSource { source }
        } else {
            let program = snapshot.canvas(canvas).and_then(|c| c.active_scene);
            let placed = [edit, program].into_iter().flatten().find_map(|id| {
                let scene = snapshot.scene(id)?;
                let mut found = None;
                scene.walk(&mut |i| {
                    if found.is_none() && i.source_id() == Some(source) {
                        found = Some(i.clone());
                    }
                });
                Some((id, found?))
            });
            match placed {
                Some((scene, item)) => remove_item_command(&snapshot, scene, &item),
                None => return,
            }
        };
        let removed: Vec<ItemId> = snapshot
            .items_using(source)
            .into_iter()
            .map(|(_, item)| item)
            .collect();
        if self.exec(command) {
            if self.selected_source == Some(source) {
                self.selected_source = None;
            }
            if self.selection.is_some_and(|s| removed.contains(&s)) {
                self.selection = None;
            }
            self.refresh();
            self.toast(format!("Removed {name} — Ctrl+Z to undo"), false);
        }
    }

    fn duplicate_selected(&mut self) {
        let Some((scene, item)) = self.selected() else {
            return;
        };
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(s) = snapshot.scene(scene) else {
            return;
        };
        let Some((parent, index)) = s.locate_item(item.id) else {
            return;
        };
        let mut commands = Vec::new();
        let mut copy = fresh_ids(&item);
        copy.transform.position += Vec2::splat(24.0);
        // Source items get their own independent copy of the source.
        if let Some(source) = item.source_id().and_then(|id| snapshot.source(id)) {
            let mut def = source.clone();
            def.id = SourceId::new();
            def.name = unique_name(
                &source.name,
                snapshot.sources.iter().map(|s| s.name.as_str()),
            );
            copy.content = ItemContent::Source { source: def.id };
            commands.push(Command::AddSource {
                source: def,
                index: usize::MAX,
            });
        }
        let id = copy.id;
        commands.push(Command::AddItem {
            scene,
            parent,
            index: index + 1,
            item: copy,
        });
        if self.exec(Command::Batch { commands }) {
            self.selection = Some(id);
            self.refresh();
        }
    }

    fn paste(&mut self) {
        let Some(item) = self.clipboard.clone() else {
            return;
        };
        let Some((snapshot, _, Some(scene))) = self.canvas_and_scene() else {
            return;
        };
        let mut missing = false;
        fn check(item: &SceneItem, snapshot: &Project, missing: &mut bool) {
            match &item.content {
                ItemContent::Source { source } => *missing |= snapshot.source(*source).is_none(),
                ItemContent::Group { items } => {
                    items.iter().for_each(|i| check(i, snapshot, missing))
                }
            }
        }
        check(&item, &snapshot, &mut missing);
        if missing {
            self.toast("The copied source no longer exists".into(), true);
            return;
        }
        let mut copy = fresh_ids(&item);
        copy.transform.position += Vec2::splat(24.0);
        let id = copy.id;
        if self.exec(Command::AddItem {
            scene,
            parent: None,
            index: usize::MAX,
            item: copy,
        }) {
            self.selection = Some(id);
            self.clipboard = Some(SceneItem {
                transform: estream_core::ItemTransform {
                    position: item.transform.position + Vec2::splat(24.0),
                    ..item.transform
                },
                ..item
            });
            self.refresh();
        }
    }

    fn move_selected(&mut self, up: bool) {
        let Some((scene, item)) = self.selected() else {
            return;
        };
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(s) = snapshot.scene(scene) else {
            return;
        };
        let Some((parent, index)) = s.locate_item(item.id) else {
            return;
        };
        let siblings = match parent {
            None => s.items.len(),
            Some(p) => match s.find_item(p).map(|i| &i.content) {
                Some(ItemContent::Group { items }) => items.len(),
                _ => return,
            },
        };
        // Higher index = drawn on top = "up" in the list.
        let target = if up {
            if index + 1 >= siblings {
                return;
            }
            index + 1
        } else {
            if index == 0 {
                return;
            }
            index - 1
        };
        self.exec(Command::MoveItem {
            scene,
            item: item.id,
            parent,
            index: target,
        });
    }

    fn group_selected(&mut self) {
        let Some((scene, item)) = self.selected() else {
            return;
        };
        let Some((snapshot, _, _)) = self.canvas_and_scene() else {
            return;
        };
        let Some(s) = snapshot.scene(scene) else {
            return;
        };
        let Some((parent, index)) = s.locate_item(item.id) else {
            return;
        };
        let name = unique_name(
            "Group",
            {
                let mut names = Vec::new();
                s.walk(&mut |i| {
                    if let Some(n) = &i.name {
                        names.push(n.clone())
                    }
                });
                names
            }
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .into_iter(),
        );
        let group = SceneItem::group(name, vec![item.clone()]);
        let group_id = group.id;
        if self.exec(Command::Batch {
            commands: vec![
                Command::RemoveItem {
                    scene,
                    item: item.id,
                },
                Command::AddItem {
                    scene,
                    parent,
                    index,
                    item: group,
                },
            ],
        }) {
            self.selection = Some(group_id);
            self.refresh();
        }
    }

    // ------------------------------------------------------------ palette

    pub fn palette_filter(&mut self, query: &str) {
        let mut candidates: Vec<(String, String, String, String)> = actions::ACTIONS
            .iter()
            .filter(|a| a.in_palette)
            .map(|a| {
                (
                    a.id.to_owned(),
                    a.title.to_owned(),
                    a.category.to_owned(),
                    a.shortcut.map(|s| s.label()).unwrap_or_default(),
                )
            })
            .collect();
        if let Some((snapshot, canvas, active)) = self.canvas_and_scene() {
            for scene in snapshot.scenes_of(canvas) {
                if Some(scene.id) != active {
                    candidates.push((
                        format!("scene:{}", scene.id),
                        format!("Go to scene: {}", scene.name),
                        "Scenes".into(),
                        String::new(),
                    ));
                }
            }
            if let Some(scene) = active.and_then(|id| snapshot.scene(id)) {
                scene.walk(&mut |item| {
                    let name = item
                        .name
                        .clone()
                        .or_else(|| {
                            item.source_id()
                                .and_then(|s| snapshot.source(s))
                                .map(|s| s.name.clone())
                        })
                        .unwrap_or_else(|| "Group".into());
                    candidates.push((
                        format!("item:{}", item.id),
                        format!("Select: {name}"),
                        "Sources".into(),
                        String::new(),
                    ));
                });
            }
        }
        let mut scored: Vec<_> = candidates
            .into_iter()
            .enumerate()
            .filter_map(|(order, c)| {
                actions::fuzzy_score(query, &format!("{} {}", c.1, c.2)).map(|s| (s, order, c))
            })
            .collect();
        if !query.trim().is_empty() {
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        let entries: Vec<PaletteEntry> = scored
            .into_iter()
            .take(12)
            .map(|(_, _, (id, title, category, hint))| PaletteEntry {
                id: id.into(),
                title: title.into(),
                category: category.into(),
                hint: hint.into(),
            })
            .collect();
        self.palette_model.set_vec(entries);
    }
}

/// A key press while a hotkey is being recorded.
enum Recorded {
    /// A modifier on its own, or a refused key: keep listening.
    Listening,
    Cancelled,
    Chord(estream_project::Chord),
}

/// Editor choices with the ids behind them.
struct AutomationPickers {
    scenes: Vec<(SceneId, String)>,
    sources: Vec<(SourceId, String)>,
    /// (action id, "Category — Title")
    actions: Vec<(String, String)>,
    /// Soundboard pads.
    pads: Vec<(estream_core::PadId, String)>,
}

impl estream_automation::Host for App {
    fn run_action(&mut self, id: &str) -> bool {
        if actions::by_id(id).is_none() {
            return false;
        }
        self.run_id(id);
        true
    }

    fn save_clip(&mut self, before: Duration, after: Duration) -> Result<(), String> {
        self.request_clip(before, after)
    }

    fn confirm_key_stop(&mut self, output: estream_api::Output) -> bool {
        let (arm, ask) = match output {
            estream_api::Output::Stream => (&mut self.end_arm, "Press again to end the stream"),
            estream_api::Output::Record => (&mut self.record_arm, "Press again to stop recording"),
            _ => return true,
        };
        let go = arm.press(crate::confirm::Origin::Key, Instant::now());
        if !go {
            self.toast(ask.into(), false);
        }
        go
    }

    fn built_in_variable(&self, key: &str) -> Option<String> {
        if estream_project::variables::is_channel(key) {
            return Some(self.channel.get(key.trim()).unwrap_or_default().to_owned());
        }
        // As text sources show them (the overlay tick keeps these current).
        estream_project::variables::BUILT_IN
            .contains(&key)
            .then(|| estream_capture::media::text_vars::fill(&format!("{{{key}}}")))
    }
}

impl App {
    fn reload_page(&mut self, source: SourceId) -> Result<(), String> {
        let p = self.engine.as_ref().ok_or("no setup is open")?.snapshot();
        match p.source(source) {
            Some(s) if s.kind == "browser" => {
                estream_capture::media::browser::reload(&source.to_string());
                Ok(())
            }
            Some(_) => Err("that source isn't a web page".into()),
            None => Err("the source no longer exists".into()),
        }
    }
}

/// This machine's LAN address (what remote controllers on other devices connect to).
fn local_ip() -> Option<String> {
    // Connecting a UDP socket sends nothing; it only picks the outgoing interface.
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then(|| ip.to_string())
}

/// The app side of the remote control API: studio mode, outputs and players go through the
/// same actions as the buttons.
impl estream_api::Studio for App {
    fn engine(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    fn live_numbers(&self) -> Result<serde_json::Value, String> {
        self.mcp_live_numbers()
    }

    fn read_chat(
        &self,
        limit: usize,
        since: Option<&str>,
        platform: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        self.mcp_read_chat(limit, since, platform)
    }

    fn recordings(&mut self, limit: usize) -> Result<serde_json::Value, String> {
        self.mcp_recordings(limit)
    }

    fn settings_backups(&self) -> Result<serde_json::Value, String> {
        self.mcp_settings_backups()
    }

    fn backup_settings(&mut self, name: &str) -> Result<serde_json::Value, String> {
        self.mcp_backup_settings(name)
    }

    fn restore_settings(&mut self, name: &str) -> Result<serde_json::Value, String> {
        self.mcp_restore_settings(name)
    }

    fn channel_variables(&self) -> Vec<(String, String)> {
        estream_project::variables::CHANNEL
            .iter()
            .map(|name| {
                let value = self.channel.get(name).unwrap_or_default();
                ((*name).to_owned(), value.to_owned())
            })
            .collect()
    }

    fn going_live(&self) -> Option<String> {
        let asks = self.details.as_ref()?.going_live()?;
        Some(if asks {
            "Waiting for the user: Clutch's Go live window is open for them to check the \
             details and click Go live"
        } else {
            "Getting ready: Clutch is preparing the platforms' broadcasts, and the destinations \
             start in a few seconds"
        }
        .into())
    }

    fn outputs(&self) -> Vec<estream_api::studio::OutputInfo> {
        self.mcp_outputs()
    }

    fn set_output(
        &mut self,
        name: &str,
        enabled: Option<bool>,
        canvas: Option<&str>,
    ) -> Result<String, String> {
        self.mcp_set_output(name, enabled, canvas)
    }

    fn output_action(
        &mut self,
        name: &str,
        action: estream_api::studio::OutputAction,
    ) -> Result<String, String> {
        self.mcp_output_action(name, action)
    }

    fn live_outputs(&mut self) -> Result<estream_api::studio::Later, String> {
        self.mcp_live_outputs()
    }

    fn stream_details(&mut self, platform: &str) -> Result<estream_api::studio::Later, String> {
        self.mcp_details(platform, None)
    }

    fn set_stream_details(
        &mut self,
        platform: &str,
        values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<estream_api::studio::Later, String> {
        self.mcp_details(platform, Some(values.clone()))
    }

    fn canvas_image(
        &mut self,
        canvas: Option<&str>,
        long_side: u32,
    ) -> Result<estream_api::studio::Later, String> {
        self.mcp_canvas_image(canvas, long_side)
    }

    fn collection_name(&self) -> String {
        App::collection_name(self)
    }

    fn record_directory(&self) -> PathBuf {
        self.settings.recording.folder.clone()
    }

    fn studio_mode(&self) -> bool {
        self.studio
    }

    fn set_studio_mode(&mut self, enabled: bool) {
        if enabled != self.studio {
            self.toggle_studio();
        }
    }

    fn preview_scene(&self) -> Option<SceneId> {
        self.studio.then_some(self.preview_scene).flatten()
    }

    fn set_preview_scene(&mut self, scene: SceneId) -> Result<(), String> {
        let canvas = self
            .engine
            .as_ref()
            .and_then(|e| e.snapshot().scene(scene).map(|s| s.canvas))
            .ok_or("that scene no longer exists")?;
        let current = self
            .engine
            .as_ref()
            .and_then(|e| self.canvas_of(&e.snapshot()).map(|c| c.id));
        if current != Some(canvas) {
            self.canvas_select(&canvas.to_string());
        }
        self.show_in_preview(canvas, scene);
        Ok(())
    }

    fn trigger_studio_transition(&mut self) -> Result<(), String> {
        if self.preview_scene.is_none() {
            return Err("the Preview is empty".into());
        }
        self.studio_go("go");
        Ok(())
    }

    fn output_status(&self, output: estream_api::Output) -> estream_api::OutputStatus {
        use estream_api::{Output, OutputStatus};
        use std::sync::atomic::Ordering::Relaxed;
        match output {
            Output::Stream => {
                let Some(stream) = self.stream.as_ref().filter(|s| s.is_active()) else {
                    return OutputStatus::default();
                };
                let dests = stream.destinations();
                OutputStatus {
                    active: true,
                    reconnecting: dests
                        .iter()
                        .any(|d| d.state() == estream_media::StreamState::Reconnecting),
                    duration: stream.elapsed(),
                    bytes: dests.iter().map(|d| d.stats.bytes.load(Relaxed)).sum(),
                    skipped_frames: dests
                        .iter()
                        .map(|d| d.stats.network.dropped.load(Relaxed))
                        .sum(),
                    total_frames: stream
                        .encoders()
                        .into_iter()
                        .map(|s| s.frames.load(Relaxed))
                        .sum(),
                }
            }
            Output::Record => match self.recording.as_ref().and_then(|r| Some((r, r.stats()?))) {
                Some((rec, stats)) => OutputStatus {
                    active: true,
                    reconnecting: false,
                    duration: rec.elapsed(),
                    bytes: stats.bytes.load(Relaxed),
                    skipped_frames: stats.dropped.load(Relaxed),
                    total_frames: stats.frames.load(Relaxed),
                },
                None => OutputStatus::default(),
            },
            Output::ReplayBuffer => OutputStatus {
                // Clip mode's buffer counts too, so tools can save clips from it.
                active: self.replay.is_some() || self.clipper.buffering(),
                ..Default::default()
            },
            Output::VirtualCam => OutputStatus {
                active: self.vcam.as_ref().is_some_and(|c| {
                    !matches!(c.state(), estream_media::vcam::VcamState::Failed(_))
                }),
                ..Default::default()
            },
        }
    }

    fn set_output_active(
        &mut self,
        output: estream_api::Output,
        active: bool,
    ) -> Result<Option<PathBuf>, String> {
        use estream_api::Output;
        let running = |app: &App| app.output_status(output).active;
        if running(self) == active {
            return Ok(None);
        }
        match output {
            Output::Stream => self.toggle_stream(),
            Output::Record => self.toggle_recording(),
            Output::ReplayBuffer => self.toggle_replay(),
            Output::VirtualCam => {
                // Installing needs Windows' permission prompt: only from Clutch itself.
                let installed = estream_vcam::control::registration()
                    == estream_vcam::control::Registration::Installed;
                if active && !installed {
                    return Err(
                        "install the virtual camera in Clutch first (Settings → Virtual camera)"
                            .into(),
                    );
                }
                self.toggle_vcam();
            }
        }
        let getting_ready =
            output == Output::Stream && estream_api::Studio::going_live(self).is_some();
        if active && !running(self) && !getting_ready {
            return Err(match output {
                Output::Stream => "couldn't go live (check the stream destinations in Clutch)",
                Output::Record => "couldn't start recording (see Clutch for details)",
                Output::ReplayBuffer => "couldn't start the replay buffer",
                Output::VirtualCam => "couldn't start the virtual camera (see Clutch for details)",
            }
            .into());
        }
        Ok((!active && output == Output::Record)
            .then(|| self.last_recording.clone())
            .flatten())
    }

    fn start_countdown(&mut self, key: &str, spec: &str) -> Result<(), String> {
        self.start_countdown_now(key, spec)
    }

    fn reload_source(&mut self, source: SourceId) -> Result<(), String> {
        self.reload_page(source)
    }

    fn save_replay(&mut self) -> Result<(), String> {
        let secs = self.settings.clips.hotkey_seconds.clamp(5, 600) as u64;
        self.request_clip(Duration::from_secs(secs), Duration::ZERO)
    }

    fn last_replay(&self) -> Option<PathBuf> {
        self.last_replay.clone()
    }

    fn last_recording(&self) -> Option<PathBuf> {
        self.last_recording.clone()
    }

    fn media_status(&self, source: SourceId) -> Option<estream_api::MediaStatus> {
        use estream_api::MediaState;
        use estream_media::player::PlayState;
        let player = estream_media::player::get(&source.to_string())?;
        let s = player.status();
        let state = match s.state {
            PlayState::Idle => MediaState::None,
            PlayState::Playing => MediaState::Playing,
            PlayState::Paused => MediaState::Paused,
            PlayState::Ended => MediaState::Ended,
        };
        Some(estream_api::MediaStatus {
            state,
            duration: s.duration,
            position: (state != MediaState::None).then_some(s.position),
        })
    }

    fn media_action(
        &mut self,
        source: SourceId,
        action: estream_api::MediaAction,
    ) -> Result<(), String> {
        use estream_api::MediaAction;
        use estream_media::player::PlayState;
        let player = estream_media::player::get(&source.to_string())
            .ok_or("the media source isn't loaded")?;
        match action {
            MediaAction::Play if player.status().state == PlayState::Ended => {
                player.set_paused(false);
                player.restart();
            }
            MediaAction::Play => player.set_paused(false),
            MediaAction::Pause => player.set_paused(true),
            MediaAction::Stop => {
                player.restart();
                player.set_paused(true);
            }
            MediaAction::Restart => {
                player.set_paused(false);
                player.restart();
            }
            MediaAction::Next => player.next(),
            MediaAction::Previous => player.previous(),
        }
        Ok(())
    }

    fn media_seek(&mut self, source: SourceId, position: Duration) -> Result<(), String> {
        let player = estream_media::player::get(&source.to_string())
            .ok_or("the media source isn't loaded")?;
        player.seek(position);
        Ok(())
    }

    fn system_stats(&self) -> Option<(f64, f64, f64)> {
        let s = self.monitor.system();
        Some((
            s.cpu_process,
            s.memory_bytes as f64 / 1_048_576.0,
            s.disk_free.map_or(0.0, |b| b as f64 / 1_048_576.0),
        ))
    }

    fn macro_names(&self) -> Vec<String> {
        self.engine
            .as_ref()
            .map(|e| {
                e.snapshot()
                    .automation
                    .macros
                    .iter()
                    .map(|m| m.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn run_macro(&mut self, name: &str) -> Result<(), String> {
        let mut runner = self.runner.take().ok_or("macros are busy")?;
        let result = runner.run_by_name(self, name, Instant::now());
        self.runner = Some(runner);
        result
    }

    fn setups(&self) -> Vec<String> {
        self.setup_list()
    }

    fn health_alerts(&self) -> Vec<estream_api::HealthAlert> {
        self.monitor
            .alerts()
            .into_iter()
            .map(|a| estream_api::HealthAlert {
                severity: match a.severity {
                    estream_health::Severity::Problem => "problem",
                    _ => "warning",
                }
                .into(),
                title: a.title,
                detail: a.detail,
                advice: a.advice,
            })
            .collect()
    }

    fn add_marker(&mut self) -> Result<(), String> {
        let Some((path, started, markers)) = &mut self.markers else {
            return Err("Clutch isn't recording, so there's nothing to mark. \
                        Start a recording first."
                .into());
        };
        markers.push(estream_clips::markers::Marker {
            kind: estream_clips::EventKind::Manual,
            game: None,
            at: started.elapsed().as_secs_f64(),
        });
        markers.save(path).map_err(|e| e.to_string())
    }

    fn pad_names(&self) -> Vec<String> {
        self.board_pad_names()
    }

    fn play_pad(&mut self, pad: &str) -> Result<(), String> {
        self.play_pad_named(pad)
    }

    fn stop_pads(&mut self) {
        self.stop_all_pads();
    }

    fn templates(&self) -> Vec<estream_api::TemplateInfo> {
        crate::templates::all()
            .into_iter()
            .map(|t| estream_api::TemplateInfo {
                variables: crate::templates::variables(&t)
                    .into_iter()
                    .map(|v| (v.name, v.kind, v.label))
                    .collect(),
                scenes: t.scenes.iter().map(|s| s.name.clone()).collect(),
                id: t.id,
                name: t.name,
                description: t.description,
            })
            .collect()
    }

    fn apply_template(
        &mut self,
        template: &str,
        target: estream_api::TemplateTarget,
        values: &serde_json::Map<String, serde_json::Value>,
        camera: bool,
    ) -> Result<String, String> {
        let t = crate::templates::find(template).ok_or_else(|| {
            let names: Vec<String> = crate::templates::all()
                .into_iter()
                .map(|t| format!("“{}”", t.name))
                .collect();
            format!(
                "There's no template named “{template}”. Templates: {}.",
                names.join(", ")
            )
        })?;
        match target {
            estream_api::TemplateTarget::Canvases(names) => {
                let snapshot = self.engine.as_ref().ok_or("no setup is open")?.snapshot();
                let canvases: Vec<CanvasId> = if names.is_empty() {
                    snapshot.canvases.iter().map(|c| c.id).collect()
                } else {
                    names
                        .iter()
                        .map(|n| {
                            snapshot
                                .canvases
                                .iter()
                                .find(|c| c.name.eq_ignore_ascii_case(n.trim()))
                                .map(|c| c.id)
                                .ok_or_else(|| format!("There's no canvas named “{n}”"))
                        })
                        .collect::<Result<_, _>>()?
                };
                let options = crate::templates::Options {
                    camera,
                    ..Default::default()
                };
                let command = crate::templates::add(&snapshot, &canvases, &t, options, values)?;
                let engine = self.engine.as_ref().ok_or("no setup is open")?;
                engine.execute(command).map_err(|e| e.to_string())?;
                self.dirty = true;
                self.refresh();
                Ok(format!(
                    "Added {}'s scenes ({}) to {} canvas{}; Ctrl+Z in Clutch undoes it",
                    t.name,
                    t.scenes
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    canvases.len(),
                    if canvases.len() == 1 { "" } else { "es" }
                ))
            }
            estream_api::TemplateTarget::NewSetup { name, layout } => {
                use estream_api::TemplateLayout;
                if let Some(why) = self.setup_busy() {
                    return Err(why.into());
                }
                let name = self.check_setup_name(&name)?;
                let (purpose, preset) = match layout {
                    TemplateLayout::Vertical => (
                        presets::Purpose::Vertical,
                        presets::Purpose::Vertical.preset(),
                    ),
                    TemplateLayout::Wide => (presets::Purpose::Gaming, presets::ultrawide()),
                    TemplateLayout::Horizontal | TemplateLayout::Both => {
                        (presets::Purpose::Gaming, presets::Purpose::Gaming.preset())
                    }
                };
                let mut choices = presets::Choices::default();
                choices.set(presets::Part::Webcam, camera);
                let project = self.template_project(
                    &t,
                    purpose,
                    preset,
                    layout == TemplateLayout::Both,
                    &choices,
                    values,
                )?;
                if !self.save_setup() {
                    return Err("Couldn't save the open setup".into());
                }
                let path = self.setup_path(&name);
                persist::save(&path, &project).map_err(|e| e.to_string())?;
                self.switch_setup(path, false);
                self.refresh_setups();
                Ok(format!(
                    "Made the setup “{name}” from {} and opened it",
                    t.name
                ))
            }
        }
    }

    fn press_input_button(&mut self, source: SourceId, property: &str) -> Result<(), String> {
        let kind = self
            .engine
            .as_ref()
            .and_then(|e| e.snapshot().source(source).map(|s| s.kind.clone()))
            .ok_or("that input no longer exists")?;
        match (kind.as_str(), property) {
            ("browser", "refreshnocache" | "refresh") => {
                estream_capture::media::browser::reload(&source.to_string());
                Ok(())
            }
            _ => Err(format!("“{kind}” inputs have no “{property}” button")),
        }
    }
}

fn push_layers(
    out: &mut Vec<LayerRow>,
    items: &[SceneItem],
    depth: i32,
    snapshot: &Project,
    infos: &HashMap<SourceId, SourceInfo>,
    selection: Option<ItemId>,
    marks: &dyn Fn(&estream_project::SourceDef) -> source_rec_ui::SourceMarks,
) {
    // Topmost first, like a layer stack.
    for item in items.iter().rev() {
        let source = item.source_id().and_then(|id| snapshot.source(id));
        let mark = source.map(marks).unwrap_or_default();
        out.push(LayerRow {
            recordable: mark.recordable,
            recording: mark.recording,
            stop_armed: mark.armed,
            record_always: source.is_some_and(|s| s.record),
            camera: source.is_some_and(|s| s.kind == crate::camera::KIND),
            camera_off: source.is_some_and(|s| crate::camera::turned_off(snapshot, s)),
            id: id_str(item.id),
            name: item
                .name
                .clone()
                .or_else(|| source.map(|s| s.name.clone()))
                .unwrap_or_else(|| "Group".into())
                .into(),
            kind: source.map_or("group", |s| s.kind.as_str()).into(),
            visible: item.visible,
            locked: item.locked,
            depth,
            group: item.is_group(),
            selected: Some(item.id) == selection,
            problem: status_problem(item.source_id().and_then(|id| infos.get(&id))).into(),
        });
        if let ItemContent::Group { items } = &item.content {
            push_layers(out, items, depth + 1, snapshot, infos, selection, marks);
        }
    }
}

/// The two textures a view alternates between, each with the Slint image made for it once.
struct ShownPicture {
    pictures: [(estream_gpu::wgpu::Texture, slint::Image); 2],
    /// The one holding the latest picture.
    current: usize,
}

impl ShownPicture {
    /// The texture holding the latest picture.
    fn texture(&self) -> &estream_gpu::wgpu::Texture {
        &self.pictures[self.current].0
    }
}

/// What [`show_picture`] did with a canvas frame.
#[derive(Debug, PartialEq)]
enum Shown {
    /// The view shows the new picture once it gets this image.
    New(slint::Image),
    /// The engine left this frame's picture alone; the view keeps the last one.
    Kept,
}

/// Copies a canvas picture into one of the view's two textures on the UI's GPU device (from
/// the engine's device when it has its own) and returns that texture's image. The view must get
/// a different image for Slint to repaint it (updating one texture in place and asking for a
/// redraw left the preview at a few frames a second), but the images are made once per size:
/// making a new one every frame costs about as much CPU again as the redraw itself.
fn show_picture(
    gpu: &GpuContext,
    shown: &mut Option<ShownPicture>,
    output: &estream_engine::CanvasOutput,
    frame: &estream_engine::CanvasFrame<'_>,
) -> Shown {
    let size = frame.preview.size();
    if shown.as_ref().is_none_or(|s| s.texture().size() != size) {
        let make = || {
            let texture = estream_gpu::create_preview_texture(gpu, size.width, size.height);
            slint::Image::try_from(texture.clone())
                .map(|image| (texture, image))
                .map_err(|e| tracing::error!(error = %e, "preview texture rejected"))
                .ok()
        };
        let (Some(a), Some(b)) = (make(), make()) else {
            return Shown::Kept;
        };
        *shown = Some(ShownPicture {
            pictures: [a, b],
            current: 0,
        });
    }
    let Some(view) = shown.as_mut() else {
        return Shown::Kept;
    };
    let next = view.current ^ 1;
    if !output.copy_preview(gpu, frame, &view.pictures[next].0) {
        return Shown::Kept;
    }
    view.current = next;
    Shown::New(view.pictures[next].1.clone())
}

/// How much of the studio window can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visibility {
    /// In front, with focus.
    Focused,
    /// On screen without focus (e.g. a second monitor while a game is played). Only told
    /// apart on Windows so far.
    #[cfg_attr(not(windows), allow(dead_code))]
    Background,
    /// Minimized, hidden, or covered by a fullscreen game on its monitor.
    Hidden,
}

fn window_visibility(window: &slint::Window) -> Visibility {
    if window.is_minimized() || !window.is_visible() {
        return Visibility::Hidden;
    }
    #[cfg(windows)]
    {
        use estream_capture::windows::enumerate;
        if enumerate::foreground_is_ours() {
            return Visibility::Focused;
        }
        let (pos, size) = (window.position(), window.size());
        let (x, y) = (
            pos.x + size.width as i32 / 2,
            pos.y + size.height as i32 / 2,
        );
        if enumerate::fullscreen_covers(x, y) {
            return Visibility::Hidden;
        }
        Visibility::Background
    }
    #[cfg(not(windows))]
    Visibility::Focused
}

/// Average video-thread time per frame over the last couple of seconds, in milliseconds
/// (the last frame's time until there is history).
fn render_ms(engine: &estream_engine::Engine, output: &estream_engine::CanvasOutput) -> f64 {
    engine.video_timings().filter(|t| t.frames > 0).map_or(
        output
            .stats
            .last_render_ns
            .load(std::sync::atomic::Ordering::Relaxed) as f64
            / 1e6,
        |t| t.total.avg.as_secs_f64() * 1e3,
    )
}

/// What the Montages page needs from the app.
fn montage_ctx<'a>(
    gpu: &'a estream_gpu::GpuContext,
    settings: &Settings,
    library: &'a estream_clips::Library,
    recording_now: Vec<PathBuf>,
) -> crate::montage::Ctx<'a> {
    crate::montage::Ctx {
        gpu,
        montages: settings.recording.folder.join("Montages"),
        recordings: settings.recording.folder.clone(),
        recording_now,
        library,
        sort: settings.clips.library_sort,
        intro: settings.clips.montage_intro.clone(),
        outro: settings.clips.montage_outro.clone(),
    }
}

/// Copies a scene's current picture (on the UI's device) into its thumbnail texture (made on
/// first use, and again when the canvas size changes). Returns whether a new thumbnail was
/// made, so the scene cards need rebuilding; later copies update the texture the card already
/// shows.
fn snap_thumb(
    gpu: &GpuContext,
    thumbs: &mut HashMap<SceneId, (estream_gpu::wgpu::Texture, slint::Image)>,
    scene: SceneId,
    picture: &estream_gpu::wgpu::Texture,
) -> bool {
    use estream_gpu::wgpu;
    let size = picture.size();
    let fresh = thumbs.get(&scene).is_none_or(|(t, _)| t.size() != size);
    if fresh {
        // Made like the engine's own preview textures, which the UI already accepts.
        let texture = estream_gpu::create_preview_texture(gpu, size.width, size.height);
        let image = match slint::Image::try_from(texture.clone()) {
            Ok(image) => image,
            Err(e) => {
                tracing::warn!(error = %e, "scene thumbnail rejected");
                return false;
            }
        };
        thumbs.insert(scene, (texture, image));
    }
    let Some((texture, _)) = thumbs.get(&scene) else {
        return false;
    };
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("scene thumbnail"),
        });
    encoder.copy_texture_to_texture(picture.as_image_copy(), texture.as_image_copy(), size);
    gpu.queue.submit([encoder.finish()]);
    fresh
}

/// A short canvas description for the top bar: "1080p60", "1080p30 vertical" or "1440×1080 · 60".
fn canvas_tag(width: u32, height: u32, fps: &str) -> String {
    if width * 9 == height * 16 {
        format!("{height}p{fps}")
    } else if height * 9 == width * 16 {
        format!("{width}p{fps} vertical")
    } else {
        format!("{width}×{height} · {fps}")
    }
}

/// Checks a setup name against the existing ones (`taken`): not empty, short, usable as a
/// file name, and not used yet (ignoring letter case). Returns the trimmed name.
fn check_setup_name(name: &str, taken: &[String]) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    if name.chars().count() > 60 {
        return Err("Use a shorter name".into());
    }
    if name.ends_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err(r#"A name can't contain < > : " / \ | ? * or end with a dot"#.into());
    }
    let lower = name.to_lowercase();
    if lower.ends_with(".recovery") || lower.ends_with(".broken") {
        return Err("Pick another name".into());
    }
    if taken.iter().any(|t| t.eq_ignore_ascii_case(name)) {
        return Err("There's already a setup with that name".into());
    }
    Ok(name.to_owned())
}

/// Meter position (0..1) for a linear level on a -60..0 dB scale.
fn meter_position(level: f32) -> f32 {
    let db = estream_engine::audio_engine::db::from_gain(level);
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// The Automation dialog's lists. They stay the same models for the dialog's lifetime: Slint
/// drops every row of a list that gets a new model, which broke open dropdowns in its rows.
#[derive(Default)]
struct AutoModels {
    macros: Rc<VecModel<crate::ui::MacroRow>>,
    triggers: Rc<VecModel<crate::ui::TriggerRow>>,
    steps: Rc<VecModel<crate::ui::StepRow>>,
    scenes: Rc<VecModel<SharedString>>,
    sources: Rc<VecModel<SharedString>>,
    outputs: Rc<VecModel<SharedString>>,
    actions: Rc<VecModel<SharedString>>,
    events: Rc<VecModel<SharedString>>,
    games: Rc<VecModel<SharedString>>,
    stream_events: Rc<VecModel<SharedString>>,
    pads: Rc<VecModel<SharedString>>,
    tests: Rc<VecModel<SharedString>>,
    vars: Rc<VecModel<SharedString>>,
    countdowns: Rc<VecModel<SharedString>>,
    cycles: Rc<VecModel<SharedString>>,
    checks: Rc<VecModel<SharedString>>,
}

/// The settings form's lists. The form is rebuilt from background work too (account
/// checks, update progress, health samples), so its lists keep their models like
/// [`AutoModels`]: a row with an open dropdown or a field being edited stays put.
#[derive(Default)]
struct FormModels {
    zoom_labels: Rc<VecModel<SharedString>>,
    encoders: Rc<VecModel<SharedString>>,
    canvas_names: Rc<VecModel<SharedString>>,
    rec_canvas_names: Rc<VecModel<SharedString>>,
    share_webhooks: Rc<VecModel<crate::ui::ShareWebhookRow>>,
    event_sounds: Rc<VecModel<crate::ui::EventSoundRow>>,
    live_sounds: Rc<VecModel<crate::ui::LiveSoundRow>>,
    clip_integrations: Rc<VecModel<crate::ui::ClipIntegrationRow>>,
    clip_rule_games: Rc<VecModel<SharedString>>,
    clip_rules: Rc<VecModel<crate::ui::ClipRuleRow>>,
    backup_names: Rc<VecModel<SharedString>>,
    backup_times: Rc<VecModel<SharedString>>,
}

/// `slot` as a model holding `rows`; its rows are replaced only where they differ, so rows
/// that stay the same keep their UI (and any open dropdown in them).
fn keep<T: Clone + PartialEq + 'static>(slot: &Rc<VecModel<T>>, rows: Vec<T>) -> ModelRc<T> {
    sync_model(slot, rows);
    ModelRc::from(slot.clone())
}

/// The inspector's panels, by the names their folds are saved under.
const INSPECTOR_PANELS: [&str; 19] = [
    "settings",
    "page",
    "record",
    "playback",
    "place",
    "position",
    "crop",
    "fill",
    "appearance",
    "mask",
    "edges",
    "effects",
    "motion",
    "volume",
    "hearing",
    "talk",
    "voice",
    "filters",
    "advanced",
];

/// A source's sound levels back to their defaults: volume, balance, sync offset and the push to
/// talk delay. Mute, filters, tracks and who hears it stay as they are.
fn reset_levels(a: &mut AudioConfig) {
    let d = AudioConfig::default();
    a.volume_db = d.volume_db;
    a.balance = d.balance;
    a.sync_offset_ms = d.sync_offset_ms;
    if let Some(p) = &mut a.push_to_talk {
        p.release_ms = estream_project::PushToTalk::default().release_ms;
    }
}

/// An audio filter's settings back to their defaults (settings it has no slider for stay).
fn reset_filter(f: &mut AudioFilterDef) {
    let Some(kind) = estream_engine::audio_engine::filters::kind(&f.kind) else {
        return;
    };
    if let Some(settings) = f.settings.as_object_mut() {
        for p in kind.params {
            settings.remove(p.key);
        }
    }
}

/// The source uses push to talk (not push to mute).
fn is_push_to_talk(snapshot: &Project, id: SourceId) -> bool {
    snapshot.source(id).is_some_and(|s| {
        s.audio
            .push_to_talk
            .as_ref()
            .is_some_and(|p| p.mode == estream_project::TalkMode::Talk)
    })
}

/// Which hotkey already uses a push to talk key ("" when none). Pressing that hotkey would also
/// open the microphone, since push to talk follows the key whatever else is held.
fn talk_key_conflict(snapshot: &Project, clip_hotkey: &str, key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let hit = |chord: &estream_project::Chord| chord.key.eq_ignore_ascii_case(key);
    if estream_project::Chord::parse(clip_hotkey).is_some_and(|c| hit(&c)) {
        return format!("The clip hotkey ({clip_hotkey}) also uses {key}.");
    }
    snapshot
        .automation
        .macros
        .iter()
        .filter(|m| m.enabled)
        .find_map(|m| {
            m.triggers.iter().find_map(|t| match t {
                estream_project::automation::Trigger::Hotkey { chord } if hit(chord) => Some(
                    format!("The macro \"{}\" ({}) also uses {key}.", m.name, chord),
                ),
                _ => None,
            })
        })
        .unwrap_or_default()
}

fn inspector_fold<'a>(folds: &'a mut InspectorFolds, panel: &str) -> Option<&'a mut bool> {
    Some(match panel {
        "settings" => &mut folds.settings,
        "page" => &mut folds.page,
        "record" => &mut folds.record,
        "playback" => &mut folds.playback,
        "place" => &mut folds.place,
        "position" => &mut folds.position,
        "crop" => &mut folds.crop,
        "fill" => &mut folds.fill,
        "appearance" => &mut folds.appearance,
        "mask" => &mut folds.mask,
        "edges" => &mut folds.edges,
        "effects" => &mut folds.effects,
        "motion" => &mut folds.motion,
        "volume" => &mut folds.volume,
        "hearing" => &mut folds.hearing,
        "talk" => &mut folds.talk,
        "voice" => &mut folds.voice,
        "filters" => &mut folds.filters,
        "advanced" => &mut folds.advanced,
        _ => return None,
    })
}

/// The window's fold flags from saved panel names; unknown names are ignored.
fn inspector_folds(folded: &[String]) -> InspectorFolds {
    let mut folds = InspectorFolds::default();
    for name in folded {
        if let Some(flag) = inspector_fold(&mut folds, name) {
            *flag = true;
        }
    }
    folds
}

/// Where the window is and how large, to save.
fn window_state(window: &slint::Window) -> WindowState {
    let (size, pos) = (window.size(), window.position());
    WindowState {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized(),
    }
}

/// A recording's name from its file: a single source's name, which ends the file name in
/// brackets, comes first, where a narrow card still shows it.
fn recording_title(stem: &str) -> String {
    let last = |s: &str| {
        let (name, inside) = s.strip_suffix(')')?.rsplit_once(" (")?;
        let some = !name.is_empty() && !inside.is_empty();
        some.then(|| (name.to_owned(), inside.to_owned()))
    };
    let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    // A second file of the same name ends in " (2)".
    let (stem, copy) = match last(stem) {
        Some((name, n)) if number(&n) => (name, format!(" ({n})")),
        _ => (stem.to_owned(), String::new()),
    };
    match last(&stem) {
        Some((name, source)) => format!("{source} · {name}{copy}"),
        None => stem + &copy,
    }
}

/// What can be behind a recorded source's see-through parts: black, green, blue, white.
const SOURCE_BACKGROUNDS: [estream_core::Rgba8; 4] = [
    estream_core::Rgba8::new(0, 0, 0, 255),
    estream_core::Rgba8::new(0, 255, 0, 255),
    estream_core::Rgba8::new(0, 0, 255, 255),
    estream_core::Rgba8::new(255, 255, 255, 255),
];

/// The names of the folded panels, to save.
fn folded_panels(folds: &InspectorFolds) -> Vec<String> {
    let mut folds = folds.clone();
    INSPECTOR_PANELS
        .iter()
        .filter(|name| inspector_fold(&mut folds, name).is_some_and(|flag| *flag))
        .map(|name| name.to_string())
        .collect()
}

/// Fader position (0..1) to dB: linear in dB from -60 to 0; the bottom is silence.
fn fader_to_db(position: f32) -> f32 {
    if position <= 0.005 {
        -100.0
    } else {
        60.0 * (position.clamp(0.0, 1.0) - 1.0)
    }
}

fn db_to_fader(db: f32) -> f32 {
    if db <= -60.0 {
        0.0
    } else {
        (db / 60.0 + 1.0).clamp(0.0, 1.0)
    }
}

/// Applies a gradient edit to `paint`: "select", "move", "add" or "remove" a color (`index`),
/// or set the "angle", center ("cx", "cy") or "radius" (`value`). `selected` follows the edited
/// color. `Ok(true)` when the paint changed, `Ok(false)` when only the selection did, and an
/// error message when the edit isn't possible.
fn edit_gradient(
    paint: &mut estream_core::Paint,
    selected: &mut usize,
    action: &str,
    index: i32,
    value: f32,
) -> Result<bool, String> {
    use estream_core::{GradientStop, Paint, paint::MAX_STOPS};
    let i = usize::try_from(index).unwrap_or(0);
    let count = paint.stops().len();
    let at = value.clamp(0.0, 1.0);
    let color_there = paint.color_at(at);
    match (action, &mut *paint) {
        ("select", _) => {
            *selected = i.min(count.saturating_sub(1));
            return Ok(false);
        }
        (_, Paint::Solid { .. }) => return Ok(false),
        ("add", Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => {
            if count >= MAX_STOPS {
                return Err(format!("A gradient has at most {MAX_STOPS} colors"));
            }
            // After every color at or before it.
            let pos = stops.iter().filter(|s| s.at <= at).count();
            stops.insert(pos, GradientStop::new(color_there, at));
            *selected = pos;
        }
        ("remove", Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => {
            if count <= 2 {
                return Err("A gradient needs at least 2 colors".into());
            }
            if i < stops.len() {
                stops.remove(i);
            }
        }
        // A color moves only between its neighbours, so the order (and the handle being
        // dragged) stays the same.
        ("move", Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => {
            if i < stops.len() {
                let lo = if i > 0 { stops[i - 1].at } else { 0.0 };
                let hi = stops.get(i + 1).map_or(1.0, |s| s.at);
                stops[i].at = value.clamp(lo, hi);
            }
        }
        ("angle", Paint::Linear { angle, .. }) => *angle = value.round(),
        ("cx" | "cy", Paint::Radial { center, .. }) => {
            center[usize::from(action == "cy")] = value.clamp(0.0, 1.0);
        }
        ("radius", Paint::Radial { radius, .. }) => *radius = value.clamp(0.05, 3.0),
        _ => return Ok(false),
    }
    *paint = paint.normalized();
    *selected = (*selected).min(paint.stops().len().saturating_sub(1));
    Ok(true)
}

/// Sets the color of stop `index` and returns it as the selected stop.
fn set_stop_color(paint: &mut estream_core::Paint, index: i32, color: Rgba8) -> usize {
    use estream_core::Paint;
    let i = usize::try_from(index).unwrap_or(0);
    if let Paint::Linear { stops, .. } | Paint::Radial { stops, .. } = paint
        && let Some(s) = stops.get_mut(i)
    {
        s.color = color;
    }
    *paint = paint.normalized();
    i.min(paint.stops().len().saturating_sub(1))
}

/// The inspector's "Fill empty space" fields for an item's fill.
fn fill_fields(inspect: &mut Inspect, fill: &ItemFill, stop: usize) {
    match fill {
        ItemFill::None => inspect.fill_kind = 0,
        ItemFill::Frosted {
            blur,
            dim,
            saturation,
        } => {
            inspect.fill_kind = 1;
            (inspect.fill_blur, inspect.fill_dim, inspect.fill_saturation) =
                (*blur, *dim, *saturation);
        }
        ItemFill::Paint { paint } if !paint.is_gradient() => {
            inspect.fill_kind = 2;
            inspect.fill_color = to_color(paint.first_color());
            inspect.fill_hex = hex(paint.first_color()).into();
        }
        ItemFill::Paint { paint } => {
            inspect.fill_kind = 3;
            let mut row = PropRow {
                key: "item-fill".into(),
                label: "Gradient".into(),
                kind: "gradient".into(),
                stop: stop as i32,
                ..Default::default()
            };
            fill_gradient_row(&mut row, paint);
            inspect.fill_gradient = row;
        }
    }
}

/// Fills a "gradient" row: its stops, shape and a preview strip (stops left to right).
fn fill_gradient_row(row: &mut PropRow, paint: &estream_core::Paint) {
    use estream_core::Paint;
    let stops: Vec<GradientStopRow> = paint
        .stops()
        .iter()
        .map(|s| GradientStopRow {
            at: s.at,
            color: to_color(s.color),
            hex: hex(s.color).into(),
        })
        .collect();
    row.stops = ModelRc::new(VecModel::from(stops));
    match paint {
        Paint::Linear { angle, .. } => row.angle = *angle,
        Paint::Radial { center, radius, .. } => {
            row.radial = true;
            (row.center_x, row.center_y, row.radius) = (center[0], center[1], *radius);
        }
        Paint::Solid { .. } => {}
    }
    const WIDTH: u32 = 256;
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(WIDTH, 1);
    for (x, px) in buffer.make_mut_slice().iter_mut().enumerate() {
        let c = paint.color_at((x as f32 + 0.5) / WIDTH as f32);
        *px = slint::Rgba8Pixel::new(c.r, c.g, c.b, c.a);
    }
    row.preview = slint::Image::from_rgba8(buffer);
}

/// A setting row's binding: whether it can be bound, the variable it is bound to and its value,
/// and the variables that fit it.
fn bind_fields(
    row: &mut PropRow,
    p: &estream_engine::Property,
    source: &SourceDef,
    variables: &[estream_project::Variable],
) {
    row.bindable = crate::variables_ui::bindable(&p.kind);
    if !row.bindable {
        return;
    }
    if let Some(v) = source
        .bindings
        .get(&p.key)
        .and_then(|id| estream_project::variables::by_id(variables, *id))
    {
        row.bound = v.name.as_str().into();
        row.bound_value = v
            .value
            .display(crate::variables_ui::now_ms())
            .replace('\n', " · ")
            .into();
    }
    let choices: Vec<SharedString> = variables
        .iter()
        .filter(|v| crate::variables_ui::fits(&p.kind, v))
        .map(|v| v.name.as_str().into())
        .collect();
    row.bind_choices = ModelRc::new(VecModel::from(choices));
}

/// The page input of browser source `def` whose setting is `key`.
fn page_input(def: &SourceDef, key: &str) -> Option<estream_capture::media::page_fields::Field> {
    if def.kind != "browser" {
        return None;
    }
    let file = def.settings.get("file")?.as_str()?.trim();
    let manifest = estream_capture::media::page_fields::load(
        &estream_capture::media::page_fields::resolve(file),
    )?
    .ok()?;
    manifest.fields.iter().find(|f| f.key() == key).cloned()
}

/// Builds a property row for the inspector from a schema property and its current value.
pub(crate) fn prop_row(p: &estream_engine::Property, value: &serde_json::Value) -> PropRow {
    let mut row = PropRow {
        key: p.key.clone().into(),
        label: p.label.clone().into(),
        hint: p.hint.clone().into(),
        ..Default::default()
    };
    match &p.kind {
        PropKind::Bool => {
            row.kind = "bool".into();
            row.flag = value.as_bool().unwrap_or_default();
        }
        PropKind::Int { min, max, step } => {
            row.kind = "int".into();
            row.number = value.as_f64().unwrap_or_default() as f32;
            (row.minimum, row.maximum, row.step) = (*min as f32, *max as f32, *step as f32);
        }
        PropKind::Float { min, max, step } => {
            row.kind = "float".into();
            row.number = value.as_f64().unwrap_or_default() as f32;
            (row.minimum, row.maximum, row.step) = (*min as f32, *max as f32, *step as f32);
            row.decimals = if *step >= 1.0 { 0 } else { 2 };
        }
        PropKind::Text { multiline } => {
            row.kind = if *multiline { "multiline" } else { "text" }.into();
            row.text = value.as_str().unwrap_or_default().into();
        }
        PropKind::Font => {
            row.kind = "text".into();
            row.text = value.as_str().unwrap_or_default().into();
        }
        PropKind::Path { .. } => {
            row.kind = "path".into();
            row.text = value.as_str().unwrap_or_default().into();
        }
        PropKind::Button { text } => {
            row.kind = "button".into();
            row.text = text.as_str().into();
        }
        PropKind::Color => {
            row.kind = "color".into();
            let c = serde_json::from_value::<Rgba8>(value.clone()).unwrap_or(Rgba8::WHITE);
            row.color = to_color(c);
            row.text = hex(c).into();
        }
        PropKind::Gradient => {
            row.kind = "gradient".into();
            let paint = serde_json::from_value::<estream_core::Paint>(value.clone())
                .unwrap_or_default()
                .normalized();
            fill_gradient_row(&mut row, &paint);
        }
        PropKind::Select { options } => {
            row.kind = "select".into();
            row.options = ModelRc::new(VecModel::from(
                options
                    .iter()
                    .map(|o| SharedString::from(o.label.as_str()))
                    .collect::<Vec<_>>(),
            ));
            row.index = options
                .iter()
                .position(|o| o.value == *value)
                .map_or(-1, |i| i as i32);
        }
    }
    row
}

/// The macro runner. On Linux the window-focus trigger uses the clip detector's X11 probe.
fn new_runner() -> estream_automation::Runner {
    #[allow(unused_mut)]
    let mut runner = estream_automation::Runner::new(true);
    #[cfg(target_os = "linux")]
    runner.set_focus_probe(|| {
        estream_clips::platform::foreground().map(|f| estream_automation::focus::Foreground {
            program: f.program,
            title: f.title,
        })
    });
    runner
}

/// Source types for the "Add source" dialog: everything registered, plus upcoming types.
fn source_types(registry: &estream_engine::SourceRegistry) -> Vec<SourceType> {
    let order = [
        "display_capture",
        "window_capture",
        "game_capture",
        "camera",
        "image",
        "text",
        "color",
        "test_pattern",
    ];
    let mut types: Vec<SourceType> = order
        .iter()
        .filter_map(|k| registry.get(k))
        .chain(
            registry
                .types()
                .iter()
                .filter(|t| !order.contains(&t.kind.as_str())),
        )
        .filter(|t| t.is_available())
        // The soundboard adds its own sources.
        .filter(|t| !t.kind.starts_with("soundboard"))
        .map(|t| SourceType {
            kind: t.kind.clone().into(),
            title: t.name.clone().into(),
            description: t.description.clone().into(),
            available: true,
        })
        .collect();
    for (kind, title, description) in [
        ("media", "Media file", "Video and audio files and playlists"),
        ("browser", "Browser", "Web pages, alerts and chat widgets"),
    ] {
        if registry.get(kind).is_none() {
            types.push(SourceType {
                kind: kind.into(),
                title: title.into(),
                description: description.into(),
                available: false,
            });
        }
    }
    types
}
/// Wires every UI callback to the controller and starts the UI timers.
pub fn install(app: &Shared, w: &AppWindow) -> Vec<slint::Timer> {
    // Runs `f` with the controller; defers if the controller is already borrowed
    // (e.g. a callback fired while another one is still running).
    fn with(app: &Shared, f: impl FnOnce(&mut App) + 'static) {
        match app.try_borrow_mut() {
            Ok(mut a) => f(&mut a),
            Err(_) => {
                let app = app.clone();
                slint::Timer::single_shot(Duration::ZERO, move || with(&app, f));
            }
        }
    }
    macro_rules! on {
        ($setter:ident, |$a:ident $(, $arg:ident)*| $body:expr) => {{
            let app = app.clone();
            w.$setter(move |$($arg),*| {
                $(let $arg = $arg.clone();)*
                with(&app, move |$a| { $body; });
            });
        }};
    }

    // Name pickers narrow their lists in Rust (Slint has no substring test).
    w.global::<Matching>().on_names(|names, query| {
        let names: Vec<SharedString> = names.iter().collect();
        let found: Vec<SharedString> =
            crate::name_match::matching(names.iter().map(SharedString::as_str), &query)
                .into_iter()
                .map(SharedString::from)
                .collect();
        ModelRc::new(VecModel::from(found))
    });

    // Variable suggestions in text sources' text, from the names and values the overlay tick
    // keeps (a shared list, so they answer even while the controller is busy).
    {
        let g = w.global::<VarHints>();
        let hints = app.borrow().var_hints.clone();
        let list = hints.clone();
        g.on_suggest(move |text, cursor| {
            let list = list.borrow();
            let rows: Vec<VarHint> =
                crate::var_hints::suggest(&list, &text, cursor.max(0) as usize)
                    .into_iter()
                    .map(|h| VarHint {
                        name: h.name.as_str().into(),
                        group: h.group.into(),
                        value: h.value.as_str().into(),
                    })
                    .collect();
            ModelRc::new(VecModel::from(rows))
        });
        g.on_fill(|text, cursor, name| {
            let (text, cursor) = crate::var_hints::insert(&text, cursor.max(0) as usize, &name);
            VarFill {
                text: text.into(),
                cursor: cursor as i32,
            }
        });
        g.on_unknown(move |text| {
            let list = hints.borrow();
            let unknown = crate::var_hints::unknown(&text, |n| crate::var_hints::known(&list, n));
            if unknown.is_empty() {
                SharedString::new()
            } else {
                format!("No variable named {}", unknown.join(", ")).into()
            }
        });
    }

    // The color picker (a global, so any swatch can open it).
    {
        let g = w.global::<ColorPicking>();
        g.set_wheel(hue_ring_image(400));
        g.set_checker(checker_image());
        g.on_hex(|c| hex(from_color(c)).into());
        g.on_parse(|t| parse_hex_color(&t).map(to_color).unwrap_or_default());
        g.on_valid(|t| parse_hex_color(&t).is_some());
        let a = app.clone();
        g.on_request(move |target, color, x, y| {
            with(&a, move |a| a.picker_request(&target, color, x, y));
        });
        let a = app.clone();
        g.on_changed(move |color| with(&a, move |a| a.picker_changed(color)));
        let a = app.clone();
        g.on_closed(move || with(&a, |a| a.picker_close()));
        let a = app.clone();
        g.on_eyedropper(move || with(&a, |a| a.picker_eyedropper()));
        let a = app.clone();
        g.on_preview_picked(move |fx, fy| with(&a, move |a| a.picker_preview_picked(fx, fy)));
    }
    {
        let app = app.clone();
        w.on_key(move |text, ctrl, shift, alt| match app.try_borrow_mut() {
            Ok(mut a) => a.key(&text, ctrl, shift, alt),
            Err(_) => false,
        });
    }
    {
        let app = app.clone();
        w.on_preview_wheel(move |x, y, dx, dy| match app.try_borrow_mut() {
            Ok(mut a) => a.preview_wheel(x, y, dx, dy),
            Err(_) => false,
        });
    }
    on!(on_preview_pointer, |a, kind, x, y, px, shift, alt, ctrl| a
        .pointer(&kind, x, y, px, Modifiers { shift, alt, ctrl }));
    on!(on_scene_activate, |a, id| a.scene_activate(&id));
    on!(on_scene_add, |a| a.scene_add());
    on!(on_scene_duplicate, |a, id| a.scene_duplicate(&id));
    on!(on_scene_copy_to, |a, id, canvas| a
        .scene_copy_to(&id, &canvas));
    on!(on_scene_remove, |a, id| a.scene_remove(&id));
    on!(on_scene_rename, |a, id, name| a.scene_rename(&id, &name));
    on!(on_layer_select, |a, id| a.layer_select(&id));
    on!(on_layer_toggle_visible, |a, id| a.layer_toggle(&id, false));
    on!(on_layer_toggle_lock, |a, id| a.layer_toggle(&id, true));
    on!(on_action, |a, id| a
        .run_from(&id, crate::confirm::Origin::Button));
    on!(on_inspect_edit, |a, field, v| a.inspect_edit(&field, v));
    on!(on_inspect_text, |a, field, v| a.inspect_text(&field, &v));
    on!(on_inspect_color, |a, c| a.inspect_color(c));
    on!(on_inspect_option, |a, field, i| a.inspect_option(&field, i));
    on!(on_fill_gradient, |a, act, i, v| a.fill_gradient(&act, i, v));
    on!(on_fill_gradient_color, |a, i, c| a
        .fill_gradient_color(i, c));
    on!(on_fill_gradient_text, |a, i, t| a.fill_gradient_text(i, &t));
    on!(on_inspect_toggle, |a, field, v| a.inspect_toggle(&field, v));
    on!(on_inspect_commit, |a| a.commit());
    on!(on_palette_query_changed, |a, q| a.palette_filter(&q));
    on!(on_palette_run, |a, id| a
        .run_from(&id, crate::confirm::Origin::Key));
    on!(on_add_source_pick, |a, kind| a.add_source(&kind));
    on!(on_chat_text_width, |a, width| a
        .chat_emotes
        .set_width(width));
    on!(on_game_audio_answer, |a, capture, remember| a
        .game_audio_answer(capture, remember));
    on!(on_wizard_create, |a| a.wizard_create());
    on!(on_wizard_cancel, |a| a.wizard_cancel());
    on!(on_tour_nav, |a, action| a.tour_nav(&action));
    on!(on_chat_select, |a, i| a.chat_select(i));
    on!(on_chat_pointer, |a, kind, x, y, button, dx, dy| a
        .chat
        .pointer(&kind, x, y, button, dx, dy));
    on!(on_chat_key, |a, text, down, ctrl, shift, alt| a
        .chat
        .key(&text, down, ctrl, shift, alt));
    on!(on_chat_home, |a| if let Some(p) = a.chat.page() {
        p.home()
    });
    on!(on_chat_reload, |a| if let Some(p) = a.chat.page() {
        p.reload()
    });
    on!(on_chat_resized, |a, w, h| a.chat_resized(w, h));
    on!(on_chat_send, |a, text, target| a.chat_send(&text, target));
    on!(on_chat_toggle_chime, |a| a.chat_toggle_chime());
    on!(
        on_signin_pointer,
        |a, kind, x, y, button, dx, dy| if let Some(d) = &mut a.signin {
            d.pointer(&kind, x, y, button, dx, dy)
        }
    );
    on!(
        on_signin_key,
        |a, text, down, ctrl, shift, alt| if let Some(d) = &mut a.signin {
            d.key(&text, down, ctrl, shift, alt)
        }
    );
    on!(on_signin_resized, |a, w, h| a.signin_resized(w, h));
    on!(on_signin_browser, |a| a.twitch_open());
    on!(on_signin_cancel, |a| a.twitch_cancel());
    on!(on_setup_pick, |a, i| a.setup_pick(i));
    on!(on_setup_action, |a, id| a.setup_action(&id));
    on!(on_setup_confirm, |a, name| a.setup_confirm(&name));
    on!(on_obs_import_act, |a, what, value| a
        .obs_import_act(&what, value));
    on!(on_template_act, |a, what, index| a
        .template_act(&what, index));
    on!(on_setup_cancel, |a| a.setup_cancel());
    on!(on_wizard_purpose_changed, |a, i| a
        .wizard_purpose_changed(i));
    on!(on_wizard_toggled, |a, key| a.wizard_toggled(&key));
    on!(on_golive_pick, |a, i| a.golive_pick(i));
    on!(on_golive_key_edited, |a, t| a.golive_key_edited(&t));
    on!(on_golive_open_key_page, |a| a.golive_open_key_page());
    on!(on_golive_go, |a| a.golive_go());
    on!(on_golive_signin, |a| a.golive_signin());
    on!(on_prelive_answer, |a, go| a.prelive_answer(go));
    on!(on_uncover_answer, |a, show| a.uncover_answer(show));
    on!(on_source_record, |a, id| a.source_record(&id));
    on!(on_source_record_always, |a, id| a.source_record_always(&id));
    on!(on_camera_switch, |a, id| a.camera_switch(&id));
    on!(on_source_load_answer, |a, answer| a
        .source_load_answer(answer));
    on!(on_characters_act, |a, what, id, index| a
        .characters_act(&what, &id, index));
    on!(on_characters_name, |a, name| a.characters_name(&name));
    on!(on_characters_number, |a, key, value| a
        .characters_number(&key, value));
    on!(on_characters_dismiss, |a| a.characters_close());
    on!(on_prelive_optimize_clicked, |a| a.prelive_optimize());
    on!(on_golive_more, |a| a.golive_more());
    on!(on_go_live_clicked, |a| a.go_live_clicked());
    on!(on_details_text, |a, i, field, value| a
        .details_text(i, &field, &value));
    on!(on_details_key_text, |a, i, field, value| a
        .details_key_text(i, &field, &value));
    on!(on_details_key_page, |a, i| a.details_key_page(i));
    on!(on_details_flag, |a, i, field, value| a
        .details_flag(i, &field, value));
    on!(on_details_thumbnail, |a, i, what| a
        .details_thumbnail(i, &what));
    on!(on_details_choose, |a, i, field, value| a
        .details_choose(i, &field, value));
    on!(on_details_retry, |a, i| a.details_retry(i));
    on!(on_details_get_key, |a, i| a.details_get_key(i));
    on!(on_details_studio, |a, i| a.details_studio(i));
    on!(on_details_skip, |a, i| a.details_skip(i));
    on!(on_details_set_ask, |a, v| a.details_set_ask(v));
    on!(on_details_canvas_picked, |a, i| a.details_canvas(i));
    on!(on_details_dest_canvas_picked, |a, d, c| a
        .details_dest_canvas(d, c));
    on!(on_details_go, |a| a.details_go());
    on!(on_details_save, |a| a.details_save());
    on!(on_details_set_picked, |a, i| a.details_set_picked(i));
    on!(on_details_set_new, |a, name| a.details_set_new(&name));
    on!(on_details_set_rename, |a, name| a.details_set_rename(&name));
    on!(on_details_set_delete, |a| a.details_set_delete());
    on!(on_details_closed, |a| a.details_closed());
    on!(on_recovery_restore, |a| a.recovery(true));
    on!(on_recovery_discard, |a| a.recovery(false));
    on!(on_toggle_theme, |a| a.toggle_theme());
    on!(on_prop_flag, |a, k, v| a.prop_flag(&k, v));
    on!(on_prop_number, |a, k, v| a.prop_number(&k, v));
    on!(on_prop_text, |a, k, v| a.prop_text(&k, &v));
    on!(on_prop_pick_text, |a, k, v| a.prop_pick_text(&k, &v));
    on!(on_prop_color, |a, k, v| a.prop_color(&k, v));
    on!(on_prop_gradient, |a, k, act, i, v| a
        .prop_gradient(&k, &act, i, v));
    on!(on_prop_gradient_color, |a, k, i, c| a
        .prop_gradient_color(&k, i, c));
    on!(on_prop_gradient_text, |a, k, i, t| a
        .prop_gradient_text(&k, i, &t));
    on!(on_prop_index, |a, k, i| a.prop_index(&k, i));
    on!(on_prop_browse, |a, k| a.prop_browse(&k));
    on!(on_prop_bind, |a, k, v| a.prop_bind(&k, &v));
    on!(on_browser_connect, |a| a.connect_page_inputs());
    on!(on_prop_refresh, |a| a.prop_refresh());
    on!(on_audio_set, |a, k, v| a.audio_set(&k, v));
    on!(on_filter_add, |a, i| a.filter_add(i));
    on!(on_filter_remove, |a, id| a.filter_remove(&id));
    on!(on_filter_toggle, |a, id, v| a.filter_toggle(&id, v));
    on!(on_filter_param, |a, id, k, v| a.filter_param(&id, &k, v));
    on!(on_filter_move, |a, id, up| a.filter_move(&id, up));
    on!(on_mixer_select, |a, id| a.mixer_select(&id));
    on!(on_mixer_fader, |a, id, v| a.mixer_fader(&id, v));
    on!(on_mixer_mute, |a, id| a.mixer_mute(&id));
    on!(on_mixer_reset, |a| a.mixer_reset());
    on!(on_talk_key_event, |a, t, down| a.talk_key_event(&t, down));
    on!(on_filter_reset, |a, id| a.filter_reset(&id));
    on!(on_mixer_talk, |a, id, down| a.mixer_talk(&id, down));
    on!(on_audio_talk_key, |a, t| a.audio_talk_key(&t));
    on!(on_mixer_clear_clip, |a, id| a.mixer_clear_clip(&id));
    on!(on_mixer_remove, |a, id| a.mixer_remove(&id));
    on!(on_audio_remove, |a| a.audio_remove());
    on!(on_canvas_size_changed, |a| a.canvas_size_changed());
    on!(on_canvas_background_color, |a, c| a
        .canvas_background_color(c));
    on!(on_canvas_background_text, |a, t| a
        .canvas_background_text(&t));
    on!(on_canvas_background_style, |a, s| a
        .canvas_background_style(s));
    on!(on_canvas_background_gradient, |a, act, i, v| a
        .canvas_background_gradient(&act, i, v));
    on!(on_canvas_background_gradient_color, |a, i, c| a
        .canvas_background_gradient_color(i, c));
    on!(on_canvas_background_gradient_text, |a, i, t| a
        .canvas_background_gradient_text(i, &t));
    on!(on_canvas_settings_apply, |a| a.canvas_settings_apply());
    on!(on_canvas_settings_cancel, |a| a.canvas_settings_cancel());
    on!(on_settings_set, |a, k, v| a.settings_set(&k, v));
    on!(on_automation_edit, |a, f, i, v| a.automation_edit(&f, i, v));
    on!(on_automation_text, |a, f, i, s| a
        .automation_text(&f, i, &s));
    on!(on_automation_key, |a, t, c, al, s, m| a
        .automation_key(&t, c, al, s, m));
    on!(on_board_act, |a, k, v| a.board_act(&k, &v));
    on!(on_pad_set, |a, k, t, v| a.pad_set(&k, &t, v));
    on!(on_board_key, |a, t, c, al, s, m| a
        .board_key(&t, c, al, s, m));
    // Files dropped on the window become soundboard pads while the soundboard is open.
    // The middle, back and forward mouse buttons reach the key handlers as keys of their own,
    // so they can be set as hotkeys and push to talk keys.
    {
        use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
        let app = app.clone();
        let weak = w.as_weak();
        w.window().on_winit_window_event(move |_, event| {
            match event {
                winit::event::WindowEvent::DroppedFile(path) => {
                    let path = path.clone();
                    with(&app, move |a| a.dropped_file(path));
                }
                winit::event::WindowEvent::MouseInput { state, button, .. } => {
                    use winit::event::MouseButton;
                    let i = match button {
                        MouseButton::Middle => 0,
                        MouseButton::Back => 1,
                        MouseButton::Forward => 2,
                        _ => return EventResult::Propagate,
                    };
                    let c = estream_automation::hotkeys::MOUSE_BUTTONS[i].1;
                    let text = slint::SharedString::from(c.to_string());
                    let event = if state.is_pressed() {
                        slint::platform::WindowEvent::KeyPressed { text }
                    } else {
                        slint::platform::WindowEvent::KeyReleased { text }
                    };
                    // After winit's event is handled, not inside it.
                    let weak = weak.clone();
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        if let Some(w) = weak.upgrade() {
                            w.window().dispatch_event(event);
                        }
                    });
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }
    on!(on_clips_action, |a, f, i, v| a.clips_action(&f, i, v));
    on!(on_montage_action, |a, f, i, v| a.montage_action(&f, i, v));
    on!(on_short_action, |a, f, i, v| a.short_action(&f, i, v));
    on!(on_short_text, |a, f, s| a.short_text(&f, &s));
    on!(on_montage_text, |a, f, s| a.montage_text(&f, &s));
    on!(on_montage_key, |a, t, c, s| a.montage_key(&t, c, s));
    on!(on_clips_text, |a, f, s| a.clips_text(&f, &s));
    on!(on_settings_text, |a, k, v| a.settings_text(&k, &v));
    on!(on_live_toggle, |a, i| a.live_toggle(i.max(0) as usize));
    on!(on_live_start_selected, |a| a.live_start_selected());
    on!(on_var_act, |a, k, id, v| a.var_act(&k, &id, &v));
    on!(on_transition_set, |a, k, v| a.transition_set(&k, v));
    on!(on_studio_go, |a, m| a.studio_go(&m));
    on!(on_shader_apply, |a, c| a.shader_apply(&c));
    on!(on_shader_example, |a| a.shader_example());
    on!(on_vfilter_add, |a, i| a.vfilter_add(i));
    on!(on_vfilter_remove, |a, id| a.vfilter_remove(&id));
    on!(on_vfilter_toggle, |a, id, v| a.vfilter_toggle(&id, v));
    on!(on_vfilter_param, |a, id, k, v| a.vfilter_param(&id, &k, v));
    on!(on_vfilter_move, |a, id, up| a.vfilter_move(&id, up));
    on!(on_vfilter_browse, |a, id| a.vfilter_browse(&id));
    on!(on_vfilter_code, |a, id| a.vfilter_code(&id));
    on!(on_media_control, |a, c| a.media_control(&c));
    on!(on_media_seek, |a, f| a.media_seek(f));
    on!(on_browser_reload, |a| a.browser_reload());
    on!(on_canvas_select, |a, id| a.canvas_select(&id));
    on!(on_canvas_add, |a, i| a.canvas_add(i));
    on!(on_canvas_remove, |a, id| a.canvas_remove(&id));
    on!(on_canvas_menu, |a, id, action, preset| a
        .canvas_menu(&id, &action, preset));
    on!(on_canvas_rename, |a, id, name| a.canvas_rename(&id, &name));
    on!(on_settings_browse, |a| a.settings_browse());
    on!(on_share_copy_link, |a, i| a
        .share_copy_link(i.max(0) as usize));
    on!(on_share_copy, |a, t| a.share_copy(&t));
    on!(on_share_site, |a, s, t| a.share_site(&s, &t));
    on!(on_share_discord, |a, i, t| a
        .share_discord(i.max(0) as usize, &t));
    on!(on_share_add_webhook, |a, n, u| a.share_add_webhook(&n, &u));
    on!(on_toast_act, |a| a.toast_act());

    {
        let app = app.clone();
        w.window().on_close_requested(move || {
            if let Ok(mut a) = app.try_borrow_mut() {
                a.shutdown();
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    let tick = slint::Timer::default();
    {
        let app = app.clone();
        tick.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(4),
            move || {
                if let Ok(mut a) = app.try_borrow_mut() {
                    a.tick();
                }
            },
        );
    }
    vec![tick]
}

/// A `#rrggbb` name colour, lightened when too dark to read on the dark chat background
/// (platforms let people pick navy or black).
fn parse_color(hex: &str) -> Option<slint::Color> {
    let hex = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    let (r, g, b) = (
        (v >> 16) as f32,
        ((v >> 8) & 0xff) as f32,
        (v & 0xff) as f32,
    );
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    // Mix toward white until the colour is about as bright as the muted text.
    let lift = ((110.0 - luma) / (255.0 - luma).max(1.0)).clamp(0.0, 1.0);
    let up = |c: f32| (c + (255.0 - c) * lift).round() as u8;
    Some(slint::Color::from_rgb_u8(up(r), up(g), up(b)))
}

/// A template's card in the picker, with its preview colors.
fn template_card(t: &crate::templates::Template) -> TemplateCard {
    let rgb = |hex: u32| slint::Color::from_rgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    // (background top, bottom, accent, ink, panel)
    let (top, bottom, accent, ink, panel) = match t.id.as_str() {
        "frost" => (0x0d1a2e, 0x04070d, 0x8ec5ff, 0xeef6ff, 0x14233a),
        "neon" => (0x1c0a3a, 0x07020f, 0xff3fa4, 0xfff4fb, 0x2a0d45),
        "arena" => (0x1d2028, 0x0b0c10, 0xffd60a, 0xf5f6f8, 0x23262e),
        "clean" => (0xf4efe6, 0xebe3d6, 0xff5a1f, 0x16130f, 0xfffdf9),
        _ => (0x1a1a1a, 0x0d0d0d, 0x6aa0ff, 0xffffff, 0x2a2a2a),
    };
    TemplateCard {
        id: t.id.as_str().into(),
        name: t.name.as_str().into(),
        description: t.description.as_str().into(),
        bg_top: rgb(top),
        bg_bottom: rgb(bottom),
        accent: rgb(accent),
        ink: rgb(ink),
        panel: rgb(panel),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_template_pages_go_when_a_setup_opens() {
        let mut p = Project::new_default(1920, 1080, estream_core::Rational::fps(60));
        let page =
            |file: &str| SourceDef::new(file, "browser", serde_json::json!({ "file": file }));
        let shown = page("template:frost/live/index.html");
        let leftover = page("template:frost/brb/index.html");
        let own = page("D:/pages/brb.html");
        p.scenes[0].items.push(SceneItem::source(shown.id));
        let keep = [shown.id, own.id];
        p.sources = vec![shown, leftover, own];
        drop_leftover_pages(&mut p);
        let left: Vec<SourceId> = p.sources.iter().map(|s| s.id).collect();
        assert_eq!(left, keep, "only the unseen template page goes");
    }

    #[test]
    fn go_live_check_lists_what_viewers_would_miss() {
        let row = |name: &str, reason: &str| ("id".to_owned(), name.to_owned(), reason.to_owned());
        // Nothing wrong: a microphone on (1) or partly muted (3), every source there.
        assert!(prelive_problems(&[], 1).is_empty());
        assert!(prelive_problems(&[], 3).is_empty(), "some mics on is fine");
        assert_eq!(prelive_problems(&[], 2), ["Your microphone is muted"]);
        assert_eq!(
            prelive_problems(&[], 0),
            ["No microphone in this setup, so viewers won't hear you"]
        );
        assert_eq!(
            prelive_problems(&[row("Game", "Waiting for a game"), row("Webcam", "")], 1),
            ["Game: Waiting for a game", "Webcam is unavailable"]
        );
    }

    #[test]
    fn go_live_box_offers_the_account() {
        assert_eq!(
            golive_signin_label(Service::Twitch, None),
            "Sign in with Twitch"
        );
        assert_eq!(
            golive_signin_label(Service::Kick, Some("someone")),
            "Use my Kick account (someone)"
        );
        assert_eq!(
            golive_signin_label(Service::Facebook, None),
            "",
            "no sign-in"
        );
    }

    #[test]
    fn preview_notice_names_the_first_unavailable_source() {
        let row = |name: &str, reason: &str| ("id".to_owned(), name.to_owned(), reason.to_owned());
        assert_eq!(preview_notice(&[]), "");
        assert_eq!(
            preview_notice(&[row("Game", "Waiting for a game")]),
            "Game: Waiting for a game"
        );
        assert_eq!(
            preview_notice(&[row("Webcam", "")]),
            "Webcam is unavailable"
        );
        assert_eq!(
            preview_notice(&[
                row("Game", "Waiting"),
                row("Webcam", "Gone"),
                row("Mic", "Gone")
            ]),
            "Game: Waiting and 2 more"
        );
    }

    #[test]
    fn a_scene_shows_the_hotkey_of_a_macro_that_only_switches_to_it() {
        use estream_project::{Automation, Chord, Macro, Step, Trigger};
        let (live, brb) = (SceneId::new(), SceneId::new());
        let mut switch = Macro::new("Switch to Live");
        switch.triggers.push(Trigger::Hotkey {
            chord: Chord::parse("Ctrl+Alt+1").unwrap(),
        });
        switch.steps.push(Step::SwitchScene {
            scene: live,
            cut: false,
        });
        // Doing more than switching, or having no key yet, doesn't label the scene.
        let mut busy = switch.clone();
        busy.steps.push(Step::SaveReplay);
        busy.steps[0] = Step::SwitchScene {
            scene: brb,
            cut: false,
        };
        let mut unset = Macro::new("Switch to BRB");
        unset.triggers.push(Trigger::Hotkey {
            chord: Chord::default(),
        });
        unset.steps.push(Step::SwitchScene {
            scene: brb,
            cut: false,
        });
        let keys = scene_hotkeys(&Automation {
            macros: vec![switch, busy, unset],
        });
        assert_eq!(keys.get(&live).map(String::as_str), Some("Ctrl+Alt+1"));
        assert!(!keys.contains_key(&brb));
        assert!(
            switch_macro_scene(&{
                let mut m = Macro::new("x");
                m.steps.push(Step::SwitchScene {
                    scene: brb,
                    cut: false,
                });
                m
            })
            .is_none(),
            "no hotkey trigger, no label"
        );
    }

    #[test]
    fn only_visible_unavailable_items_are_reported() {
        let mut p = Project::new_default(1920, 1080, Rational::fps(60));
        let cam = estream_project::SourceDef::new("Webcam", "video_capture", serde_json::json!({}));
        let game = estream_project::SourceDef::new("Game", "game_capture", serde_json::json!({}));
        let (cam_id, game_id) = (cam.id, game.id);
        p.sources.push(cam);
        p.sources.push(game);
        let mut hidden = SceneItem::source(game_id);
        hidden.visible = false;
        let nested = SceneItem::group("G", vec![SceneItem::source(cam_id)]);
        p.scenes[0].items = vec![hidden, nested];
        let problem = |id: SourceId| {
            if id == cam_id || id == game_id {
                "not found".to_string()
            } else {
                String::new()
            }
        };
        let mut out = Vec::new();
        unavailable_items(&p.scenes[0].items, &p, &problem, &mut out);
        assert_eq!(out.len(), 1, "the hidden game capture doesn't count");
        assert_eq!(out[0].1, "Webcam");
        assert_eq!(out[0].2, "not found");
    }

    #[test]
    fn resizing_a_canvas_scales_its_items_and_one_undo_restores_all() {
        let mut p = Project::new_default(1080, 1920, Rational::fps(30));
        let canvas = p.canvases[0].id;
        let mut game = SceneItem::source(SourceId::new());
        game.transform = interact::fit_to_canvas(Vec2::new(1080.0, 1920.0));
        let mut logo = SceneItem::source(SourceId::new());
        logo.transform.position = Vec2::new(540.0, 100.0);
        logo.transform.scale = Vec2::splat(0.5);
        let mut group = SceneItem::group("G", vec![SceneItem::source(SourceId::new())]);
        group.transform.position = Vec2::new(0.0, 960.0);
        let child = group.clone();
        p.scenes[0].items = vec![game, logo, group];
        // A scene on another canvas is left alone.
        let other = estream_project::Canvas::new("Wide", 1920, 1080, Rational::fps(60));
        let mut wide = Scene::new("Wide scene", other.id);
        let mut far = SceneItem::source(SourceId::new());
        far.transform.position = Vec2::new(100.0, 100.0);
        wide.items.push(far);
        p.canvases.push(other);
        p.scenes.push(wide);
        let before = p.clone();

        let mut commands = vec![Command::UpdateCanvas {
            canvas,
            patch: estream_engine::CanvasPatch {
                width: Some(1440),
                height: Some(2560),
                ..Default::default()
            },
        }];
        commands.extend(scale_items(
            &p,
            canvas,
            Vec2::new(1440.0 / 1080.0, 2560.0 / 1920.0),
        ));
        let applied = Command::Batch { commands }.apply(&mut p).unwrap();

        let items = &p.scenes[0].items;
        assert_eq!(items[0].transform.bounds, Vec2::new(1440.0, 2560.0));
        assert!((items[1].transform.position - Vec2::new(720.0, 133.333_33)).length() < 0.01);
        assert!((items[1].transform.scale - Vec2::splat(0.666_666_7)).length() < 0.001);
        assert!((items[2].transform.position - Vec2::new(0.0, 1280.0)).length() < 0.01);
        let ItemContent::Group { items: kids } = &items[2].content else {
            panic!("group")
        };
        let ItemContent::Group { items: old } = &child.content else {
            panic!("group")
        };
        assert_eq!(kids, old, "group contents stay in group space");
        assert_eq!(p.scenes[1], before.scenes[1]);

        applied.inverse.apply(&mut p).unwrap();
        assert_eq!(p, before);
    }

    #[test]
    fn recent_colors_are_newest_first_unique_and_limited() {
        let mut recent = Vec::new();
        for i in 0..20 {
            remember(&mut recent, format!("#0000{i:02x}"));
        }
        assert_eq!(recent.len(), RECENT_COLORS);
        assert_eq!(recent[0], "#000013");
        remember(&mut recent, "#00000F".into());
        assert_eq!(recent[0], "#00000F");
        assert_eq!(
            recent
                .iter()
                .filter(|c| c.eq_ignore_ascii_case("#00000f"))
                .count(),
            1,
            "picking a recent color again moves it to the front"
        );
    }

    #[test]
    fn hsv_matches_known_colors() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), [0, 255, 0]);
        assert_eq!(hsv_to_rgb(240.0, 1.0, 1.0), [0, 0, 255]);
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(200.0, 0.0, 0.5), [128, 128, 128]);
    }

    #[test]
    fn hue_ring_runs_clockwise_from_red_on_the_right() {
        // Same orientation as color.slint: hue = atan2(dy, dx) with y pointing down.
        let size = 100;
        let ring = hue_ring_image(size);
        let buffer = ring.to_rgba8().unwrap();
        let px = |x: usize, y: usize| buffer.as_slice()[y * size as usize + x];
        let right = px(98, 50);
        assert_eq!((right.r, right.a), (255, 255));
        assert!(right.g < 20 && right.b < 20, "red on the right");
        let bottom = px(50, 98);
        assert!(
            bottom.g == 255 && bottom.b < 20 && bottom.r > 100,
            "90° (yellow-green) below"
        );
        assert_eq!(px(50, 50).a, 0, "the middle is clear for the square");
    }

    #[test]
    fn gradient_edits_keep_order_and_limits() {
        use estream_core::Paint;
        let red = Rgba8::new(255, 0, 0, 255);
        let blue = Rgba8::new(0, 0, 255, 255);
        let mut paint = Paint::linear(red, blue);
        let mut stop = 0;

        // Adding takes the color already there and selects the new stop.
        assert_eq!(
            edit_gradient(&mut paint, &mut stop, "add", -1, 0.5),
            Ok(true)
        );
        assert_eq!(stop, 1);
        assert_eq!(paint.stops()[1].color, Rgba8::new(188, 0, 188, 255));

        // A dragged stop can't pass its neighbours.
        edit_gradient(&mut paint, &mut stop, "move", 1, 0.95).unwrap();
        edit_gradient(&mut paint, &mut stop, "move", 1, 2.0).unwrap();
        assert_eq!(paint.stops()[1].at, 1.0);
        edit_gradient(&mut paint, &mut stop, "move", 1, -1.0).unwrap();
        assert_eq!(paint.stops()[1].at, 0.0);

        // Never fewer than 2 or more than 8 colors.
        edit_gradient(&mut paint, &mut stop, "remove", 1, 0.0).unwrap();
        assert!(edit_gradient(&mut paint, &mut stop, "remove", 0, 0.0).is_err());
        for _ in 0..6 {
            edit_gradient(&mut paint, &mut stop, "add", -1, 0.3).unwrap();
        }
        assert_eq!(paint.stops().len(), 8);
        assert!(edit_gradient(&mut paint, &mut stop, "add", -1, 0.3).is_err());

        // Shape settings only apply to the matching kind.
        edit_gradient(&mut paint, &mut stop, "angle", -1, 179.6).unwrap();
        assert!(matches!(paint, Paint::Linear { angle: 180.0, .. }));
        assert_eq!(
            edit_gradient(&mut paint, &mut stop, "radius", -1, 2.0),
            Ok(false)
        );

        // Selecting changes nothing else.
        let copy = paint.clone();
        assert_eq!(
            edit_gradient(&mut paint, &mut stop, "select", 3, 0.0),
            Ok(false)
        );
        assert_eq!((stop, &paint), (3, &copy));
        assert_eq!(set_stop_color(&mut paint, 2, red), 2);
        assert_eq!(paint.stops()[2].color, red);
    }

    #[test]
    fn canvas_sizes_are_distinct_and_even() {
        let sizes = canvas_sizes();
        for (i, s) in sizes.iter().enumerate() {
            assert!(s.width % 2 == 0 && s.height % 2 == 0);
            assert!(
                !sizes[..i]
                    .iter()
                    .any(|o| (o.width, o.height) == (s.width, s.height))
            );
        }
        assert!(sizes.iter().any(|s| (s.width, s.height) == (2160, 3840)));
        let wide: Vec<_> = sizes.iter().filter(|s| s.label.ends_with("wide")).collect();
        assert_eq!(wide.len(), 4);
        assert!(wide.iter().all(|s| s.width > 2 * s.height));
    }

    #[test]
    fn a_recorded_source_leads_its_title() {
        let title = recording_title("Apex - Main - Clutch 2026-12-29 16-29-36 (Webcam)");
        assert_eq!(title, "Webcam · Apex - Main - Clutch 2026-12-29 16-29-36");
        assert_eq!(recording_title("Clutch 2026-12-29"), "Clutch 2026-12-29");
        assert_eq!(recording_title("(Webcam)"), "(Webcam)");
        assert_eq!(recording_title("Clutch (2)"), "Clutch (2)");
        assert_eq!(recording_title("Clutch (Cam) (2)"), "Cam · Clutch (2)");
    }

    #[test]
    fn inspector_folds_round_trip() {
        let saved = vec!["crop".to_owned(), "advanced".to_owned(), "gone".to_owned()];
        let folds = inspector_folds(&saved);
        assert!(folds.crop && folds.advanced && !folds.volume);
        assert_eq!(folded_panels(&folds), ["crop", "advanced"]);
        for name in INSPECTOR_PANELS {
            let one = inspector_folds(&[name.to_owned()]);
            assert_eq!(folded_panels(&one), [name], "{name} is saved");
        }
    }

    #[test]
    fn setup_names_are_checked() {
        let taken = vec!["My setup".to_owned()];
        assert_eq!(
            check_setup_name("  Valorant ", &taken),
            Ok("Valorant".into())
        );
        assert!(check_setup_name("", &taken).is_err());
        assert!(check_setup_name("my SETUP", &taken).is_err());
        assert!(check_setup_name("a/b", &taken).is_err());
        assert!(check_setup_name("dots.", &taken).is_err());
        assert!(check_setup_name("x.recovery", &taken).is_err());
    }

    #[test]
    fn canvas_tags_are_short() {
        assert_eq!(canvas_tag(1920, 1080, "60"), "1080p60");
        assert_eq!(canvas_tag(1080, 1920, "30"), "1080p30 vertical");
        assert_eq!(canvas_tag(1440, 1080, "60"), "1440×1080 · 60");
    }

    #[test]
    fn names_are_made_unique() {
        let existing = ["Scene", "Scene 2"];
        assert_eq!(unique_name("Scene", existing.into_iter()), "Scene 3");
        assert_eq!(unique_name("Intro", existing.into_iter()), "Intro");
    }

    #[test]
    fn hex_colors() {
        assert_eq!(
            parse_hex_color("#ff8800"),
            Some(Rgba8::new(255, 136, 0, 255))
        );
        assert_eq!(
            parse_hex_color("ff880080"),
            Some(Rgba8::new(255, 136, 0, 128))
        );
        assert_eq!(parse_hex_color("#xyz"), None);
        assert_eq!(hex(Rgba8::new(255, 136, 0, 255)), "#ff8800");
    }

    #[test]
    fn fresh_ids_are_deep() {
        let src = SourceId::new();
        let group = SceneItem::group("G", vec![SceneItem::source(src)]);
        let copy = fresh_ids(&group);
        assert_ne!(copy.id, group.id);
        let (ItemContent::Group { items: a }, ItemContent::Group { items: b }) =
            (&group.content, &copy.content)
        else {
            panic!("groups expected");
        };
        assert_ne!(a[0].id, b[0].id);
        assert_eq!(a[0].source_id(), b[0].source_id(), "sources are shared");
    }

    #[test]
    fn pasted_server_addresses_are_caught() {
        use crate::golive::key_problem;
        assert!(
            key_problem(
                None,
                "rtmps://fa723fc1b171.global-contribute.live-video.net/app/"
            )
            .is_some()
        );
        assert!(key_problem(None, "live_123 456").is_some());
        assert_eq!(key_problem(None, "live_123456_abcdef"), None);
        assert_eq!(key_problem(None, ""), None);
    }

    #[test]
    fn a_refused_stream_names_the_likely_cause() {
        use estream_media::failure::Failure;
        let refused = Failure::Refused.message();
        let tiktok = refused_reason(Service::TikTok, refused).unwrap();
        assert!(tiktok.contains("earlier LIVE"));
        assert!(refused_reason(Service::Facebook, Failure::ClosedEarly.message()).is_some());
        // Other causes, and other platforms, keep their own words.
        assert_eq!(
            refused_reason(Service::TikTok, Failure::NotFound.message()),
            None
        );
        assert_eq!(refused_reason(Service::Twitch, refused), None);
    }

    #[test]
    fn control_characters_map_to_letters() {
        assert_eq!(key_from_text("\u{b}"), Some(Key::Char('k')));
        assert_eq!(key_from_text("K"), Some(Key::Char('k')));
        assert_eq!(key_from_text("ab"), None);
    }

    #[test]
    fn voice_presets_sit_before_the_compressor_and_replace_each_other() {
        let filter = |id: &str, kind: &str| AudioFilterDef {
            id: id.into(),
            kind: kind.into(),
            enabled: true,
            settings: serde_json::json!({}),
        };
        let mut chain = vec![filter("a", "noise_suppression"), filter("b", "compressor")];
        set_voice_preset(&mut chain, 5); // Cave: reverb + echo
        let kinds: Vec<&str> = chain.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["noise_suppression", "reverb", "echo", "compressor"]);
        assert_eq!(voice_preset_index(&chain), 5);
        set_voice_preset(&mut chain, 1); // Deeper replaces it in place
        let kinds: Vec<&str> = chain.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["noise_suppression", "pitch_shift", "compressor"]);
        assert_eq!(voice_preset_index(&chain), 1);
        set_voice_preset(&mut chain, 0); // Off
        assert_eq!(chain.len(), 2);
        assert_eq!(voice_preset_index(&chain), 0);
    }

    #[test]
    fn resetting_levels_keeps_mute_filters_and_routing() {
        let mut a = AudioConfig {
            volume_db: -12.0,
            balance: 0.8,
            sync_offset_ms: 120,
            muted: true,
            tracks: 3,
            push_to_talk: Some(estream_project::PushToTalk {
                key: "V".into(),
                release_ms: 600,
                ..Default::default()
            }),
            ..AudioConfig::default()
        };
        reset_levels(&mut a);
        assert_eq!((a.volume_db, a.balance, a.sync_offset_ms), (0.0, 0.5, 0));
        assert!(a.muted);
        assert_eq!(a.tracks, 3);
        let p = a.push_to_talk.unwrap();
        assert_eq!((p.key.as_str(), p.release_ms), ("V", 200));
    }

    #[test]
    fn resetting_a_filter_clears_only_its_sliders() {
        let mut f = AudioFilterDef {
            id: "c".into(),
            kind: "compressor".into(),
            enabled: false,
            settings: serde_json::json!({ "threshold_db": -30.0, "ratio": 8.0, "note": "kept" }),
        };
        reset_filter(&mut f);
        assert_eq!(f.settings, serde_json::json!({ "note": "kept" }));
        assert!(!f.enabled);
    }

    #[test]
    fn talk_key_conflicts_name_the_hotkey() {
        let mut p = Project::default();
        assert_eq!(
            talk_key_conflict(&p, "Ctrl+V", "V"),
            "The clip hotkey (Ctrl+V) also uses V."
        );
        assert_eq!(talk_key_conflict(&p, "F9", "V"), "");
        let mut m = estream_project::automation::Macro::new("Mute all");
        m.triggers = vec![estream_project::automation::Trigger::Hotkey {
            chord: estream_project::Chord::parse("Alt+V").unwrap(),
        }];
        p.automation.macros.push(m);
        assert!(talk_key_conflict(&p, "", "V").contains("\"Mute all\""));
        assert_eq!(talk_key_conflict(&p, "", ""), "");
    }
}
