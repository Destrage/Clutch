//! App-level settings (not part of a scene collection): paths, appearance, window
//! and panel layout. Stored as JSON in the user's config directory.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Clutch's ice-blue accent.
pub const DEFAULT_ACCENT: &str = "#8ec5ff";

/// Locations of Clutch's files.
#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

/// The app's settings folder name up to 0.2, when it was called eStream.
const LEGACY_NAME: &str = "eStream";

impl Paths {
    pub fn new() -> Self {
        let root = ["CLUTCH_HOME", "ESTREAM_HOME"]
            .into_iter()
            .find_map(std::env::var_os)
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir().map(|d| d.join("Clutch")))
            .unwrap_or_else(|| PathBuf::from(".clutch"));
        Self { root }
    }

    /// Clutch's settings folder, unless a home folder is set in the environment.
    pub fn legacy_root() -> Option<PathBuf> {
        if ["CLUTCH_HOME", "ESTREAM_HOME"]
            .into_iter()
            .any(|v| std::env::var_os(v).is_some())
        {
            return None;
        }
        dirs::config_dir().map(|d| d.join(LEGACY_NAME))
    }

    /// Moves the settings folder from `legacy` to `root`, once: only when `legacy` exists and
    /// `root` doesn't yet. Copies instead when the folder can't be moved (a file in it is
    /// open), leaving `legacy` as it is. Returns whether anything was taken over.
    pub fn adopt(&self, legacy: &Path) -> std::io::Result<bool> {
        if !legacy.is_dir() || self.root.exists() {
            return Ok(false);
        }
        if let Some(parent) = self.root.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::rename(legacy, &self.root).is_err() {
            copy_dir(legacy, &self.root)?;
        }
        Ok(true)
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Downloaded updates: the local (not roaming) cache, as installers are large.
    pub fn updates(&self) -> PathBuf {
        dirs::cache_dir()
            .map(|d| d.join("Clutch").join("updates"))
            .unwrap_or_else(|| self.root.join("updates"))
    }

    /// "Now playing" credit files of music sources (read by text sources).
    pub fn now_playing(&self) -> PathBuf {
        self.root.join("now-playing")
    }

    pub fn scenes(&self) -> PathBuf {
        self.root.join("scenes")
    }

    /// Named backups of the settings file.
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// Clutch's copies of the YouTube thumbnails the user chose.
    pub fn thumbnails(&self) -> PathBuf {
        self.root.join("thumbnails")
    }

    /// Reactions shared by every setup (pages not kept to one setup).
    pub fn reactions(&self) -> PathBuf {
        self.root.join("reactions.json")
    }

    /// Macros shared by every setup (those not kept to one setup).
    pub fn macros(&self) -> PathBuf {
        self.root.join("macros.json")
    }

    /// Stream variables shared by every setup.
    pub fn variables(&self) -> PathBuf {
        self.root.join("variables.json")
    }

    /// WebM copies of soundboard videos the browser can't play: the local cache, as they can
    /// be made again.
    /// Small frames for the Clips view's scrub preview: the local cache.
    pub fn clip_previews(&self) -> PathBuf {
        dirs::cache_dir()
            .map(|d| d.join("Clutch").join("clip-previews"))
            .unwrap_or_else(|| self.root.join("clip-previews"))
    }

    pub fn soundboard_videos(&self) -> PathBuf {
        dirs::cache_dir()
            .map(|d| d.join("Clutch").join("soundboard-videos"))
            .unwrap_or_else(|| self.root.join("soundboard-videos"))
    }

    /// Media of imported soundboards (one folder per import).
    pub fn soundboard(&self) -> PathBuf {
        self.root.join("soundboard")
    }

    pub fn default_collection(&self) -> PathBuf {
        self.scenes().join("My setup.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn instance_lock(&self) -> PathBuf {
        self.root.join("instance.lock")
    }
}

/// Copies a folder tree (skipping files that can't be read, like a held lock file).
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if let Err(e) = std::fs::copy(entry.path(), &target) {
            tracing::warn!(file = %entry.path().display(), error = %e, "not copied");
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

/// How large the studio's text is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    Small,
    #[default]
    Default,
    Large,
    Larger,
    Largest,
}

impl TextSize {
    pub const ALL: [TextSize; 5] = [
        TextSize::Small,
        TextSize::Default,
        TextSize::Large,
        TextSize::Larger,
        TextSize::Largest,
    ];

    /// The factor every font size is multiplied by.
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Small => 0.9,
            TextSize::Default => 1.0,
            TextSize::Large => 1.15,
            TextSize::Larger => 1.3,
            TextSize::Largest => 1.5,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(1)
    }
}

/// Interface zoom: one of [`UiZoom::LEVELS`] percent. Saved as the number; any other number
/// is dropped by lenient parsing, so 100% is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct UiZoom(u16);

impl UiZoom {
    pub const LEVELS: [u16; 5] = [100, 125, 150, 175, 200];

    pub fn percent(self) -> u16 {
        self.0
    }

    /// The factor the OS scale factor is multiplied by.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    pub fn index(self) -> usize {
        Self::LEVELS.iter().position(|l| *l == self.0).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self(Self::LEVELS.get(i).copied().unwrap_or(100))
    }
}

impl Default for UiZoom {
    fn default() -> Self {
        Self(100)
    }
}

impl TryFrom<u16> for UiZoom {
    type Error = String;

    fn try_from(percent: u16) -> Result<Self, String> {
        if Self::LEVELS.contains(&percent) {
            Ok(Self(percent))
        } else {
            Err(format!("{percent}% is not a zoom level"))
        }
    }
}

impl From<UiZoom> for u16 {
    fn from(z: UiZoom) -> u16 {
        z.0
    }
}

/// Video encoders that opened in the last probe, and what they were probed with (Clutch
/// version and every GPU's ids and driver), so later starts skip probing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EncoderProbe {
    pub key: String,
    pub encoders: Vec<String>,
}

impl EncoderProbe {
    /// What a probe result depends on: the Clutch build (its FFmpeg) and the GPUs' drivers.
    pub fn key(gpus: &[estream_gpu::GpuInfo]) -> String {
        let mut key = env!("CARGO_PKG_VERSION").to_owned();
        for g in gpus.iter().filter(|g| !g.software) {
            key.push_str(&format!("|{:04x}:{:04x}:{}", g.vendor, g.device, g.driver));
        }
        if estream_media::encode::hardware_hidden() {
            key.push_str("|no-hw");
        }
        key
    }
}

/// How fast the hardware encoders are, measured by Optimize, and what they were measured with
/// (as [`EncoderProbe::key`]): another driver or Clutch version is measured again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EncoderSpeeds {
    pub key: String,
    pub speeds: Vec<estream_media::speed::EncoderSpeed>,
}

/// The graphics card the user picked on Settings → Performance, by name and PCI ids.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicsCard {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
}

impl GraphicsCard {
    pub fn of(gpu: &estream_gpu::GpuInfo) -> Self {
        Self {
            name: gpu.name.clone(),
            vendor: gpu.vendor,
            device: gpu.device,
        }
    }

    pub fn pick(&self) -> estream_gpu::AdapterPick {
        estream_gpu::AdapterPick {
            name: self.name.clone(),
            vendor: self.vendor,
            device: self.device,
        }
    }
}

/// A finished upload speed test.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UploadTest {
    pub kbps: f64,
    /// When it ran, in seconds since the Unix epoch.
    pub tested_at: u64,
}

impl UploadTest {
    pub fn now(kbps: f64) -> Self {
        Self {
            kbps,
            tested_at: unix_now(),
        }
    }

    /// Seconds since the test ran.
    pub fn age_seconds(&self) -> u64 {
        unix_now().saturating_sub(self.tested_at)
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether a new Game capture captures the game's sound when Desktop or Application audio
/// already plays it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameAudio {
    #[default]
    Ask,
    Capture,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLayout {
    pub scenes_width: f32,
    pub inspector_width: f32,
    pub bottom_height: f32,
    pub sources_width: f32,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            scenes_width: 220.0,
            inspector_width: 300.0,
            bottom_height: 230.0,
            sources_width: 420.0,
        }
    }
}

/// The inspector's chosen tab and folded panels, kept between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InspectorState {
    /// "source", "layout", "look" or "sound"; empty for the selection's first tab.
    pub tab: String,
    /// Names of the folded panels.
    pub folded: Vec<String>,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            tab: String::new(),
            folded: vec!["crop".into(), "advanced".into()],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub text_size: TextSize,
    /// Interface zoom in percent, on top of the OS display scaling.
    pub ui_zoom: UiZoom,
    /// The guided tour was finished or skipped, so it is not offered again.
    pub tour_done: bool,
    /// Accent color as `#rrggbb`.
    pub accent: String,
    /// The color picker's recent colors, newest first (`#rrggbb` or `#rrggbbaa`).
    pub recent_colors: Vec<String>,
    pub window: Option<WindowState>,
    pub layout: PanelLayout,
    pub inspector: InspectorState,
    pub snapping: bool,
    pub last_collection: Option<PathBuf>,
    pub recording: estream_media::RecordingSettings,
    /// Where Go Live streams to.
    pub destinations: Vec<DestinationConfig>,
    /// Each setup's named sets of stream details and its chosen one, by setup name (the details
    /// themselves are on each destination). A setup without an entry has one set, "Default".
    pub detail_sets: BTreeMap<String, DetailSets>,
    /// The obs-websocket compatible remote control server.
    pub remote: RemoteSettings,
    /// AI assistants (Model Context Protocol), on this PC only.
    pub mcp: McpSettings,
    /// Canvas shown by the virtual camera (`None` = the first canvas).
    pub vcam_canvas: Option<estream_core::CanvasId>,
    /// Clip mode, the clip hotkey, auto-clip and the clip library.
    pub clips: ClipSettings,
    /// How Clutch updates itself.
    pub updates: UpdateSettings,
    /// The connected Twitch account (viewer count, who's in chat).
    pub twitch: Option<crate::twitch::TwitchAccount>,
    /// The connected YouTube channel (its live chat and viewer count).
    pub youtube: Option<crate::youtube::YouTubeAccount>,
    /// The user's own Google Cloud OAuth client for YouTube (advanced; `None`: Clutch's own).
    pub youtube_client: Option<crate::youtube::OwnClient>,
    /// The connected Kick account (replying to Kick chat).
    pub kick: Option<crate::kick::KickAccount>,
    /// The connected Rumble channel (its chat, events and numbers).
    pub rumble: Option<crate::rumble::RumbleAccount>,
    /// A chime when a follow, sub or other stream event arrives in the chat.
    pub chat_chime: bool,
    /// A sound file per stream event kind, played instead of the chime.
    pub event_sounds: std::collections::HashMap<crate::livechat::event::StreamEventKind, PathBuf>,
    /// Event sound volume, 0..1.
    pub event_sound_volume: f32,
    /// Sounds for problems while live.
    pub live_sounds: crate::live_sounds::LiveSoundSettings,
    /// The overlay server's port (another free one is used when it's taken) and secret token.
    pub overlay_port: u16,
    pub overlay_token: String,
    /// Emotes in the chat shown as images (off: by name).
    pub chat_emotes: bool,
    /// 7TV, BetterTTV and FrankerFaceZ emotes in the chat.
    pub chat_third_party: bool,
    /// Animated emotes play (off: their first frame).
    pub chat_animate: bool,
    /// Going live opens the Go live window (stream details per platform); off: the remembered
    /// details are used without asking.
    pub ask_details: bool,
    /// The last upload speed test (Settings → Performance, Go Live).
    pub upload: Option<UploadTest>,
    /// Adding a Game capture while the game is already heard: ask, or the remembered answer.
    pub game_audio: GameAudio,
    /// Mouse wheel scrolling over the preview pans the canvas (default: off).
    pub scroll_pan: bool,
    /// Hardware encoders take frames on the GPU (default: on). Not in the UI: set it to
    /// `false` in settings.json to force CPU frames when troubleshooting.
    pub gpu_encode: bool,
    /// The preview's frame rate while live or recording (0 = the canvas rate). Outputs are
    /// unaffected. Set by the Low-end PC profile.
    pub preview_live_fps: u32,
    /// The graphics card Clutch composites on (`None` = Automatic). Applies after a restart.
    pub graphics_card: Option<GraphicsCard>,
    /// The last encoder probe (see [`EncoderProbe`]).
    pub encoder_probe: Option<EncoderProbe>,
    /// The last encoder speed test (see [`EncoderSpeeds`]).
    pub encoder_speeds: Option<EncoderSpeeds>,
    /// The share message and the Discord webhooks that announce the stream.
    pub share: ShareSettings,
    /// Single-stream settings from before multistream; read once, migrated, never written.
    #[serde(rename = "stream", skip_serializing)]
    legacy_stream: Option<estream_media::StreamSettings>,
    #[serde(rename = "stream_key_protected", skip_serializing)]
    legacy_key: Option<String>,
}

/// Sharing the stream (Settings → Stream → Sharing).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShareSettings {
    /// The share message, with placeholders (see `share::PLACEHOLDERS`).
    pub template: String,
    pub webhooks: Vec<DiscordWebhook>,
    /// The go-live announcement leaves out YouTube broadcasts set to Unlisted or Private.
    pub skip_hidden_youtube: bool,
}

impl Default for ShareSettings {
    fn default() -> Self {
        Self {
            template: crate::share::DEFAULT_TEMPLATE.into(),
            webhooks: Vec::new(),
            skip_hidden_youtube: true,
        }
    }
}

/// A Discord channel's webhook. The URL lets anyone post there, so it is a secret: kept in
/// memory, saved encrypted, never logged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordWebhook {
    pub name: String,
    #[serde(skip)]
    pub url: String,
    pub url_protected: String,
    /// Announce the stream when it goes live.
    pub on_go_live: bool,
    /// Ping @everyone in the announcement.
    pub mention_everyone: bool,
}

impl Default for DiscordWebhook {
    fn default() -> Self {
        Self {
            name: String::new(),
            url: String::new(),
            url_protected: String::new(),
            on_go_live: true,
            mention_everyone: false,
        }
    }
}

impl DiscordWebhook {
    pub fn new(name: &str, url: &str) -> Self {
        let url = url.trim().to_owned();
        Self {
            name: name.trim().to_owned(),
            url_protected: crate::secret::protect(&url),
            url,
            ..Default::default()
        }
    }
}

/// One streaming destination.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DestinationConfig {
    pub name: String,
    pub enabled: bool,
    /// `stream.key` holds the key in memory only; it is saved encrypted in `key_protected`.
    pub stream: estream_media::StreamSettings,
    pub key_protected: String,
    /// For the chat tab: the channel name (Kick, Twitch) or the live link (YouTube).
    pub channel: String,
    /// The stream details used last time on this destination's platform (the Go live window).
    pub details: StreamDetails,
    /// Each setup's named sets of details for this destination: setup name, then set name. The
    /// Go live window fills in from the open setup's chosen set first.
    pub setup_sets: BTreeMap<String, BTreeMap<String, StreamDetails>>,
    /// Before named sets: each setup's one set of details. Read once, moved into `setup_sets`
    /// as "Default" ([`Settings::migrate_detail_sets`]), and never written again.
    #[serde(skip_serializing)]
    pub setup_details: BTreeMap<String, StreamDetails>,
    /// For YouTube: whether this is the broadcast's horizontal feed or its vertical one.
    pub youtube_feed: YouTubeFeed,
}

/// Which of a dual-format YouTube stream's feeds a YouTube destination sends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeFeed {
    /// The broadcast itself: Go live details, chat, viewers, status (every YouTube destination
    /// before dual format).
    #[default]
    Horizontal,
    /// Only video, on the stream key YouTube Studio gives the vertical canvas.
    Vertical,
}

impl Default for DestinationConfig {
    fn default() -> Self {
        Self {
            name: "New destination".into(),
            enabled: true,
            stream: estream_media::StreamSettings::default(),
            key_protected: String::new(),
            channel: String::new(),
            details: StreamDetails::default(),
            setup_sets: BTreeMap::new(),
            setup_details: BTreeMap::new(),
            youtube_feed: YouTubeFeed::default(),
        }
    }
}

/// The name of a setup's first set of stream details.
pub const DEFAULT_SET: &str = "Default";

/// A setup's named sets of stream details: their names in order and the chosen one. Empty
/// names mean the one set [`DEFAULT_SET`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DetailSets {
    pub names: Vec<String>,
    pub chosen: String,
}

/// A destination's remembered stream details; only its platform's part is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamDetails {
    pub youtube: Option<crate::youtube::BroadcastDetails>,
    pub twitch: Option<crate::twitch::ChannelDetails>,
    pub kick: Option<crate::kick::ChannelDetails>,
}

impl StreamDetails {
    /// These details, with `other`'s for the platforms these don't have.
    pub fn or(self, other: &StreamDetails) -> StreamDetails {
        StreamDetails {
            youtube: self.youtube.or_else(|| other.youtube.clone()),
            twitch: self.twitch.or_else(|| other.twitch.clone()),
            kick: self.kick.or_else(|| other.kick.clone()),
        }
    }
}

impl DestinationConfig {
    /// A YouTube destination that sends only the vertical feed of the broadcast another
    /// YouTube destination stands for.
    pub fn is_vertical_feed(&self) -> bool {
        self.stream.service == estream_media::Service::YouTube
            && self.youtube_feed == YouTubeFeed::Vertical
    }

    /// `setup`'s set `set` for this destination (only the platforms it has saved).
    pub fn own_details(&self, setup: &str, set: &str) -> StreamDetails {
        self.setup_sets
            .get(setup)
            .and_then(|sets| sets.get(set))
            .cloned()
            .unwrap_or_default()
    }

    /// Keeps `details` in `setup`'s set `set`, for the platforms they hold (others stay as they
    /// were).
    pub fn keep_setup_details(&mut self, setup: &str, set: &str, details: StreamDetails) {
        let own = self
            .setup_sets
            .entry(setup.to_owned())
            .or_default()
            .entry(set.to_owned())
            .or_default();
        *own = details.or(own);
    }

    /// Sets the stream key (kept in memory, saved encrypted).
    pub fn set_key(&mut self, key: &str) {
        self.stream.key = key.trim().to_owned();
        self.key_protected = crate::secret::protect(&self.stream.key);
    }

    pub fn to_destination(&self) -> estream_media::Destination {
        estream_media::Destination {
            name: self.name.clone(),
            settings: self.stream.clone(),
        }
    }
}

/// When to clip a game event automatically, and how much around it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoRule {
    /// The game's name (as in the games table).
    pub game: String,
    pub event: estream_project::GameEventKind,
    pub enabled: bool,
    /// Seconds before and after the event.
    pub pre: u32,
    pub post: u32,
}

impl Default for AutoRule {
    fn default() -> Self {
        Self {
            game: String::new(),
            event: estream_project::GameEventKind::Kill,
            enabled: true,
            pre: 10,
            post: 3,
        }
    }
}

/// The default window around an event kind (from the add-clips design).
pub fn default_window(event: estream_project::GameEventKind) -> (u32, u32) {
    use estream_project::GameEventKind as K;
    match event {
        K::Kill | K::Knock | K::Death => (10, 3),
        K::MultiKill | K::Ace => (15, 4),
        K::RoundWin | K::MatchWin => (15, 5),
        K::Objective => (12, 3),
        K::Hype | K::Goal => (12, 4),
    }
}

/// The event kinds each integrated game reports.
pub fn integration_events(
    integration: estream_clips::Integration,
) -> &'static [estream_project::GameEventKind] {
    use estream_clips::Integration as I;
    use estream_project::GameEventKind as K;
    match integration {
        I::Cs2Gsi => &[
            K::Kill,
            K::MultiKill,
            K::Ace,
            K::RoundWin,
            K::MatchWin,
            K::Death,
        ],
        I::Dota2Gsi => &[K::Kill, K::MultiKill, K::MatchWin, K::Death],
        I::LeagueLiveClient => &[K::Kill, K::MultiKill, K::Ace, K::Objective, K::MatchWin],
        I::PubgReplay | I::FortniteReplay => &[K::Kill, K::Knock, K::MatchWin, K::Death],
        I::RocketLeagueReplay => &[K::Goal, K::MatchWin],
    }
}

/// Clips: clip mode, the clip hotkey, auto-clip and the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipSettings {
    /// Start the replay buffer by itself while a game runs.
    pub mode: bool,
    /// Replay buffer length in clip mode (seconds).
    pub buffer_seconds: u32,
    /// The clip hotkey, e.g. "F8" (empty = none).
    pub hotkey: String,
    /// Seconds the clip hotkey saves.
    pub hotkey_seconds: u32,
    /// The longest clip merged events may make.
    pub max_seconds: u32,
    /// The clips folder (`None` = `Clips` in the recording folder).
    pub folder: Option<PathBuf>,
    /// Play a sound when a clip is saved.
    pub sound: bool,
    /// Automatic clips beyond this many GB are deleted, oldest first.
    pub storage_cap_gb: f32,
    /// Integrations the user connected (the listener runs only for these).
    pub connected: Vec<estream_clips::Integration>,
    pub rules: Vec<AutoRule>,
    pub hype_game: bool,
    pub hype_mic: bool,
    pub hype_sensitivity: estream_clips::Sensitivity,
    /// Port the game state integrations post to.
    pub gsi_port: u16,
    pub cs2_token: String,
    pub dota2_token: String,
    pub user_games: Vec<estream_clips::games::UserGame>,
    pub not_games: Vec<String>,
    /// The Clips view opens on Recordings (else Clips).
    pub library_recordings: bool,
    /// The Clips view lists rows (else the grid).
    pub library_list: bool,
    /// The order of the Clips tab, and of the Recordings tab.
    pub library_sort: crate::clips::LibrarySort,
    pub recordings_sort: crate::clips::LibrarySort,
    /// Played first in every new montage.
    pub montage_intro: Option<PathBuf>,
    /// Played last in every new montage.
    pub montage_outro: Option<PathBuf>,
    /// Templates for shorts (`add-quick-shorts`); none until Make a short is first opened.
    pub short_templates: Vec<estream_montage::short::ShortTemplate>,
    /// The id of the template Make a short starts with.
    pub short_default: u64,
}

impl Default for ClipSettings {
    fn default() -> Self {
        let mut s = Self {
            mode: false,
            buffer_seconds: 120,
            hotkey: "F8".into(),
            hotkey_seconds: 30,
            max_seconds: 90,
            folder: None,
            sound: true,
            storage_cap_gb: 20.0,
            connected: Vec::new(),
            rules: Vec::new(),
            hype_game: false,
            hype_mic: false,
            hype_sensitivity: estream_clips::Sensitivity::Medium,
            gsi_port: estream_clips::integrations::gsi::DEFAULT_PORT,
            cs2_token: String::new(),
            dota2_token: String::new(),
            user_games: Vec::new(),
            not_games: Vec::new(),
            library_recordings: false,
            library_list: false,
            library_sort: Default::default(),
            recordings_sort: Default::default(),
            montage_intro: None,
            montage_outro: None,
            short_templates: Vec::new(),
            short_default: 0,
        };
        s.fill_rules();
        s
    }
}

impl ClipSettings {
    /// Adds a rule (with the default window) for every event an integrated game reports
    /// and that has none yet. Deaths start off.
    pub fn fill_rules(&mut self) {
        use estream_clips::Integration as I;
        for (integration, game) in [
            (I::Cs2Gsi, "Counter-Strike 2"),
            (I::Dota2Gsi, "Dota 2"),
            (I::LeagueLiveClient, "League of Legends"),
            (
                I::PubgReplay,
                estream_clips::integrations::replay::pubg::GAME,
            ),
            (
                I::FortniteReplay,
                estream_clips::integrations::replay::fortnite::GAME,
            ),
            (
                I::RocketLeagueReplay,
                estream_clips::integrations::replay::rocket_league::GAME,
            ),
        ] {
            for &event in integration_events(integration) {
                if !self
                    .rules
                    .iter()
                    .any(|r| r.game == game && r.event == event)
                {
                    let (pre, post) = default_window(event);
                    self.rules.push(AutoRule {
                        game: game.into(),
                        event,
                        enabled: event != estream_project::GameEventKind::Death,
                        pre,
                        post,
                    });
                }
            }
        }
    }

    /// The rule for `event` in `game`, if it is enabled.
    pub fn rule(&self, game: &str, event: estream_project::GameEventKind) -> Option<&AutoRule> {
        self.rules
            .iter()
            .find(|r| r.enabled && r.event == event && r.game.eq_ignore_ascii_case(game))
    }

    pub fn folder(&self, recording: &estream_media::RecordingSettings) -> PathBuf {
        self.folder
            .clone()
            .unwrap_or_else(|| recording.folder.join("Clips"))
    }
}

/// Remote control (obs-websocket v5) server settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteSettings {
    pub enabled: bool,
    pub port: u16,
    /// Require the password (recommended; anyone on the network could connect otherwise).
    pub auth: bool,
    /// In memory only; saved encrypted in `password_protected`.
    #[serde(skip)]
    pub password: String,
    pub password_protected: String,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 4455,
            auth: true,
            password: String::new(),
            password_protected: String::new(),
        }
    }
}

impl RemoteSettings {
    pub fn set_password(&mut self, password: &str) {
        self.password = password.trim().to_owned();
        self.password_protected = crate::secret::protect(&self.password);
    }

    /// A random 16-character password (letters and digits, no look-alikes).
    pub fn generate_password(&mut self) {
        self.set_password(&random_secret(16));
    }
}

/// Letters and digits that can't be mistaken for each other, from the OS's random source.
fn random_secret(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = vec![0u8; len];
    if getrandom::fill(&mut bytes).is_err() {
        bytes.iter_mut().for_each(|b| *b = fastrand::u8(..));
    }
    bytes
        .iter()
        .map(|b| CHARS[*b as usize % CHARS.len()] as char)
        .collect()
}

/// The AI assistant endpoint (`http://127.0.0.1:<port>/mcp`), off by default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    pub enabled: bool,
    pub port: u16,
    /// Lets assistants go live, end the stream and stop a recording.
    pub allow_outputs: bool,
    /// In memory only; saved encrypted in `token_protected`.
    #[serde(skip)]
    pub token: String,
    pub token_protected: String,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: estream_api::mcp::DEFAULT_PORT,
            allow_outputs: false,
            token: String::new(),
            token_protected: String::new(),
        }
    }
}

impl McpSettings {
    /// A new token (assistants set up with the old one stop working).
    pub fn generate_token(&mut self) {
        self.token = random_secret(32);
        self.token_protected = crate::secret::protect(&self.token);
    }
}

/// How much Clutch does about updates on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    /// Download in the background and install when Clutch closes.
    #[default]
    Auto,
    /// Say a new version is out; download only when asked.
    Notify,
    /// No checks unless the user clicks Check now.
    Off,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub mode: UpdateMode,
    /// Whether betas count (`None`: yes while this version is itself a beta).
    pub betas: Option<bool>,
    /// When Clutch last checked (Unix seconds).
    pub last_check: Option<i64>,
}

impl UpdateSettings {
    pub fn include_betas(&self) -> bool {
        self.betas
            .unwrap_or_else(|| crate::update::current().is_beta())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            text_size: TextSize::Default,
            ui_zoom: UiZoom::default(),
            tour_done: false,
            accent: DEFAULT_ACCENT.into(),
            recent_colors: Vec::new(),
            window: None,
            layout: PanelLayout::default(),
            inspector: InspectorState::default(),
            snapping: true,
            last_collection: None,
            recording: estream_media::RecordingSettings::default(),
            destinations: Vec::new(),
            detail_sets: BTreeMap::new(),
            remote: RemoteSettings::default(),
            mcp: McpSettings::default(),
            vcam_canvas: None,
            clips: ClipSettings::default(),
            updates: UpdateSettings::default(),
            twitch: None,
            youtube: None,
            youtube_client: None,
            kick: None,
            rumble: None,
            chat_chime: true,
            event_sounds: Default::default(),
            event_sound_volume: 0.8,
            live_sounds: Default::default(),
            overlay_port: 4466,
            overlay_token: String::new(),
            chat_emotes: true,
            chat_third_party: true,
            chat_animate: true,
            ask_details: true,
            upload: None,
            game_audio: GameAudio::Ask,
            scroll_pan: false,
            gpu_encode: true,
            preview_live_fps: 0,
            graphics_card: None,
            encoder_probe: None,
            encoder_speeds: None,
            share: ShareSettings::default(),
            legacy_stream: None,
            legacy_key: None,
        }
    }
}

impl Settings {
    /// Loads settings, falling back to defaults (and logging) if missing or invalid. Entries this
    /// version can't read (a newer version's values) are left out; the file is copied aside
    /// first, as saving afterwards would lose them.
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = match std::fs::read_to_string(path) {
            Ok(text) => match Self::parse_lenient(&text) {
                Ok((settings, dropped)) if dropped.is_empty() => settings,
                Ok((settings, dropped)) => {
                    tracing::warn!(
                        ?dropped,
                        "settings entries this version can't read were left out"
                    );
                    keep_invalid(path);
                    settings
                }
                Err(e) => {
                    tracing::warn!(error = %e, "invalid settings file; using defaults");
                    keep_invalid(path);
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        };
        settings.migrate();
        settings.migrate_detail_sets();
        // Integrations added since the file was saved get their default rules.
        settings.clips.fill_rules();
        // The accent before the Clutch look; anyone who kept it gets the new default.
        if settings.accent.eq_ignore_ascii_case("#6c8cff") {
            settings.accent = DEFAULT_ACCENT.into();
        }
        // Recordings named before the rename ("eStream 2026-…") get Clutch's name from now on.
        // The folder stays as chosen: earlier recordings and clips live there.
        if let Some(rest) = settings.recording.filename.strip_prefix("eStream ") {
            settings.recording.filename = format!("Clutch {rest}");
        }
        // The old default gains the setup's and canvas's names; a pattern of one's own stays.
        if settings.recording.filename == estream_media::OLD_DEFAULT_FILENAME {
            settings.recording.filename = estream_media::DEFAULT_FILENAME.into();
        }
        for d in &mut settings.destinations {
            d.stream.key = crate::secret::unprotect(&d.key_protected);
            // A custom server on Kick's own ingest is Kick (set up before the Kick preset, or by
            // pasting Kick's URL): treat it as Kick so its chat and Connect Kick work.
            if d.stream.service == estream_media::Service::Custom
                && is_kick_ingest(&d.stream.server)
            {
                d.stream.service = estream_media::Service::Kick;
            }
        }
        settings.remote.password = crate::secret::unprotect(&settings.remote.password_protected);
        settings.mcp.token = crate::secret::unprotect(&settings.mcp.token_protected);
        if let Some(t) = &mut settings.twitch {
            t.unprotect();
        }
        if let Some(y) = &mut settings.youtube {
            y.unprotect();
        }
        if let Some(c) = &mut settings.youtube_client {
            c.unprotect();
        }
        crate::youtube::set_own_client(settings.youtube_client.as_ref());
        if let Some(k) = &mut settings.kick {
            k.unprotect();
        }
        if let Some(r) = &mut settings.rumble {
            r.unprotect();
        }
        for w in &mut settings.share.webhooks {
            w.url = crate::secret::unprotect(&w.url_protected);
        }
        settings
    }

    /// Parses settings, dropping the entries that fail to read (the entry at the error's
    /// path; a missing field then fails its parent, which goes next) until the rest reads.
    /// Returns the settings and the paths dropped; errors only when the JSON itself is invalid.
    fn parse_lenient(text: &str) -> Result<(Self, Vec<String>), serde_json::Error> {
        let mut doc: serde_json::Value = serde_json::from_str(text)?;
        let mut dropped = Vec::new();
        loop {
            let err = match serde_path_to_error::deserialize::<_, Self>(&doc) {
                Ok(settings) => return Ok((settings, dropped)),
                Err(err) => err,
            };
            let mut path: Vec<_> = err.path().iter().cloned().collect();
            // An enum's variant isn't a node of its own: drop the value holding it.
            while matches!(
                path.last(),
                Some(
                    serde_path_to_error::Segment::Enum { .. }
                        | serde_path_to_error::Segment::Unknown
                )
            ) {
                path.pop();
            }
            if path.is_empty() || !remove_at(&mut doc, &path) {
                return Err(err.into_inner());
            }
            dropped.push(err.path().to_string());
        }
    }

    /// Points saved paths inside the old settings folder at the new one (after
    /// [`Paths::adopt`]). Returns whether anything changed.
    pub fn rebase(&mut self, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for path in [&mut self.last_collection, &mut self.clips.folder]
            .into_iter()
            .flatten()
        {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = to.join(rest);
                changed = true;
            }
        }
        changed
    }

    /// Turns pre-multistream single-stream settings into the first destination.
    fn migrate(&mut self) {
        let legacy = self.legacy_stream.take();
        let key = self.legacy_key.take().unwrap_or_default();
        let Some(stream) = legacy else { return };
        if !self.destinations.is_empty() || stream.server.trim().is_empty() {
            return;
        }
        let name = match stream.service {
            estream_media::Service::Custom => "Stream".to_owned(),
            service => service.label().to_owned(),
        };
        tracing::info!(%name, "migrated stream settings to a destination");
        self.destinations.push(DestinationConfig {
            name,
            enabled: true,
            stream,
            key_protected: key,
            ..Default::default()
        });
    }

    /// The enabled destinations, in order, with their settings indices.
    pub fn enabled_destinations(&self) -> Vec<(usize, estream_media::Destination)> {
        self.destinations
            .iter()
            .enumerate()
            .filter(|(_, d)| d.enabled)
            .map(|(i, d)| (i, d.to_destination()))
            .collect()
    }

    /// Before named sets each setup had one set of details per destination: they become the
    /// setup's set "Default", chosen.
    pub fn migrate_detail_sets(&mut self) {
        let mut setups = Vec::new();
        for d in &mut self.destinations {
            for (setup, details) in std::mem::take(&mut d.setup_details) {
                d.setup_sets
                    .entry(setup.clone())
                    .or_default()
                    .entry(DEFAULT_SET.to_owned())
                    .or_insert(details);
                setups.push(setup);
            }
        }
        for setup in setups {
            self.detail_sets.entry(setup).or_default();
        }
    }

    /// `setup`'s set names, in order (never empty).
    pub fn set_names(&self, setup: &str) -> Vec<String> {
        self.detail_sets
            .get(setup)
            .map(|s| s.names.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| vec![DEFAULT_SET.to_owned()])
    }

    /// `setup`'s chosen set (the first one when the choice is gone).
    pub fn chosen_set(&self, setup: &str) -> String {
        let names = self.set_names(setup);
        self.detail_sets
            .get(setup)
            .map(|s| s.chosen.clone())
            .filter(|c| names.contains(c))
            .unwrap_or_else(|| names[0].clone())
    }

    /// Makes `set` `setup`'s chosen set (ignored when it has no such set).
    pub fn choose_set(&mut self, setup: &str, set: &str) {
        if self.set_names(setup).iter().any(|n| n == set) {
            let names = self.set_names(setup);
            let entry = self.detail_sets.entry(setup.to_owned()).or_default();
            entry.names = names;
            entry.chosen = set.to_owned();
        }
    }

    /// The name, trimmed, if `setup` has no set by that name (ignoring case) besides `except`.
    fn free_set_name(
        &self,
        setup: &str,
        name: &str,
        except: Option<&str>,
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the details a name".into());
        }
        let taken = self
            .set_names(setup)
            .iter()
            .any(|n| n.to_lowercase() == name.to_lowercase() && Some(n.as_str()) != except);
        if taken {
            return Err(format!("“{name}” is already used in this setup"));
        }
        Ok(name.to_owned())
    }

    /// Adds an empty set `name` to `setup` and chooses it. Returns the name as saved.
    pub fn add_set(&mut self, setup: &str, name: &str) -> Result<String, String> {
        let name = self.free_set_name(setup, name, None)?;
        let mut names = self.set_names(setup);
        names.push(name.clone());
        self.detail_sets.insert(
            setup.to_owned(),
            DetailSets {
                names,
                chosen: name.clone(),
            },
        );
        Ok(name)
    }

    /// Renames `setup`'s set `old` to `new`, with its details on every destination. Returns
    /// the new name as saved.
    pub fn rename_set(&mut self, setup: &str, old: &str, new: &str) -> Result<String, String> {
        let names = self.set_names(setup);
        if !names.iter().any(|n| n == old) {
            return Err(format!("There are no details named “{old}”"));
        }
        let new = self.free_set_name(setup, new, Some(old))?;
        let chosen = self.chosen_set(setup);
        self.detail_sets.insert(
            setup.to_owned(),
            DetailSets {
                names: names
                    .into_iter()
                    .map(|n| if n == old { new.clone() } else { n })
                    .collect(),
                chosen: if chosen == old { new.clone() } else { chosen },
            },
        );
        for d in &mut self.destinations {
            if let Some(sets) = d.setup_sets.get_mut(setup)
                && let Some(details) = sets.remove(old)
            {
                sets.insert(new.clone(), details);
            }
        }
        Ok(new)
    }

    /// Deletes `setup`'s set `name` from every destination; the first remaining set is chosen
    /// if it was. The last set can't be deleted.
    pub fn delete_set(&mut self, setup: &str, name: &str) -> Result<(), String> {
        let mut names = self.set_names(setup);
        if !names.iter().any(|n| n == name) {
            return Err(format!("There are no details named “{name}”"));
        }
        if names.len() == 1 {
            return Err("A setup keeps at least one set of details".into());
        }
        let chosen = self.chosen_set(setup);
        names.retain(|n| n != name);
        let chosen = if chosen == name {
            names[0].clone()
        } else {
            chosen
        };
        self.detail_sets
            .insert(setup.to_owned(), DetailSets { names, chosen });
        for d in &mut self.destinations {
            if let Some(sets) = d.setup_sets.get_mut(setup) {
                sets.remove(name);
            }
        }
        Ok(())
    }

    /// A setup was renamed: its stream details go with it.
    pub fn rename_setup_details(&mut self, old: &str, new: &str) {
        for d in &mut self.destinations {
            if let Some(sets) = d.setup_sets.remove(old) {
                d.setup_sets.insert(new.to_owned(), sets);
            }
        }
        if let Some(sets) = self.detail_sets.remove(old) {
            self.detail_sets.insert(new.to_owned(), sets);
        }
    }

    /// A setup was deleted: its stream details go too.
    pub fn remove_setup_details(&mut self, setup: &str) {
        for d in &mut self.destinations {
            d.setup_sets.remove(setup);
        }
        self.detail_sets.remove(setup);
    }

    pub fn save(&self, path: &Path) {
        let result = serde_json::to_vec_pretty(self)
            .map_err(std::io::Error::other)
            .and_then(|bytes| {
                estream_project::persist::write_atomic(path, &bytes).map_err(std::io::Error::other)
            });
        if let Err(e) = result {
            tracing::error!(error = %e, "failed to save settings");
        }
    }
}

/// Removes the entry at `path` from `doc`; false when there's nothing there to remove.
fn remove_at(doc: &mut serde_json::Value, path: &[serde_path_to_error::Segment]) -> bool {
    use serde_path_to_error::Segment;
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut node = doc;
    for segment in parents {
        node = match (segment, node) {
            (Segment::Seq { index }, serde_json::Value::Array(a)) => match a.get_mut(*index) {
                Some(n) => n,
                None => return false,
            },
            (Segment::Map { key }, serde_json::Value::Object(o)) => match o.get_mut(key) {
                Some(n) => n,
                None => return false,
            },
            _ => return false,
        };
    }
    match (last, node) {
        (Segment::Seq { index }, serde_json::Value::Array(a)) if *index < a.len() => {
            a.remove(*index);
            true
        }
        (Segment::Map { key }, serde_json::Value::Object(o)) => o.remove(key).is_some(),
        _ => false,
    }
}

/// Copies an unreadable settings file to `settings.invalid-<date>-<time>.json` beside it.
fn keep_invalid(path: &Path) {
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let copy = path.with_file_name(format!("settings.invalid-{stamp}.json"));
    match std::fs::copy(path, &copy) {
        Ok(_) => tracing::warn!(copy = %copy.display(), "kept a copy of the settings file"),
        Err(e) => tracing::error!(error = %e, "couldn't copy the settings file aside"),
    }
}

/// Parses `#rrggbb` into a Slint color.
pub fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// True if the OS is in dark mode (Windows registry); defaults to dark elsewhere.
///
/// Read with the registry API, not `reg.exe`: this runs every few seconds on the UI thread,
/// and launching a console program from the windowed app flashed a console each time.
pub fn system_prefers_dark() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
        use windows::core::w;
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: `value` and `size` outlive the call; `size` is the buffer length in bytes.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut size),
            )
        };
        if status.is_ok() {
            return value == 0;
        }
    }
    true
}

/// Kick's own ingest address (its account on Amazon IVS; other IVS users have other prefixes).
fn is_kick_ingest(server: &str) -> bool {
    let rest = server.split_once("://").map_or(server, |(_, r)| r);
    rest.to_ascii_lowercase().starts_with("fa723fc1b171.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_entries_are_left_out_and_the_rest_kept() {
        let text = r#"{
            "theme": "light",
            "destinations": [{ "name": "Twitch" }],
            "clips": { "connected": ["cs2_gsi", "a_future_game"], "hotkey_seconds": 45 }
        }"#;
        let (s, dropped) = Settings::parse_lenient(text).unwrap();
        assert_eq!(dropped, ["clips.connected[1]"]);
        assert_eq!(s.theme, ThemeMode::Light);
        assert_eq!(s.destinations[0].name, "Twitch");
        assert_eq!(s.clips.connected, [estream_clips::Integration::Cs2Gsi]);
        assert_eq!(s.clips.hotkey_seconds, 45);

        let (s, dropped) =
            Settings::parse_lenient(r#"{ "theme": "neon", "chat_chime": false }"#).unwrap();
        assert_eq!(dropped, ["theme"]);
        assert_eq!(s.theme, ThemeMode::default());
        assert!(!s.chat_chime);

        let (s, dropped) =
            Settings::parse_lenient(r#"{ "text_size": "huge", "theme": "light" }"#).unwrap();
        assert_eq!(dropped, ["text_size"]);
        assert_eq!(s.text_size, TextSize::Default);
        assert_eq!(s.theme, ThemeMode::Light);
        let (s, _) = Settings::parse_lenient(r#"{ "text_size": "larger" }"#).unwrap();
        assert_eq!(s.text_size.scale(), 1.3);
        let (s, _) = Settings::parse_lenient(r#"{ "text_size": "largest" }"#).unwrap();
        assert_eq!(s.text_size.scale(), 1.5);

        let (s, dropped) =
            Settings::parse_lenient(r#"{ "ui_zoom": 333, "theme": "light" }"#).unwrap();
        assert_eq!(dropped, ["ui_zoom"]);
        assert_eq!(s.ui_zoom, UiZoom::default());
        assert_eq!(s.theme, ThemeMode::Light);
        let (s, _) = Settings::parse_lenient(r#"{ "ui_zoom": 150 }"#).unwrap();
        assert_eq!(s.ui_zoom.percent(), 150);
        assert_eq!(serde_json::to_value(s.ui_zoom).unwrap(), 150);

        assert!(Settings::parse_lenient("{ not json").is_err());
    }

    #[test]
    fn older_settings_load_without_short_templates() {
        let text = r#"{ "clips": { "montage_intro": "C:/in.mp4", "hotkey": "F9" } }"#;
        let (s, dropped) = Settings::parse_lenient(text).unwrap();
        assert!(dropped.is_empty());
        assert!(s.clips.short_templates.is_empty());
        assert_eq!(s.clips.short_default, 0);
        assert_eq!(s.clips.hotkey, "F9");
        // And they survive a save.
        let mut s = s;
        s.clips.short_templates = vec![estream_montage::short::ShortTemplate::first(
            s.clips.montage_intro.clone(),
            None,
        )];
        let back: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back.clips.short_templates, s.clips.short_templates);
    }

    #[test]
    fn unreadable_settings_are_copied_aside() {
        let dir = std::env::temp_dir().join(format!("clutch-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{ "theme": "neon", "chat_chime": false }"#).unwrap();
        let s = Settings::load(&path);
        assert!(!s.chat_chime);
        let copies: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("settings.invalid-")
            })
            .collect();
        assert_eq!(copies.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The registry read agrees with what `reg.exe` reports.
    #[cfg(windows)]
    #[test]
    fn kick_ingest_is_recognised() {
        assert!(is_kick_ingest(
            "rtmps://fa723fc1b171.global-contribute.live-video.net/app/"
        ));
        assert!(!is_kick_ingest(
            "rtmps://abc123.global-contribute.live-video.net/app/"
        ));
        assert!(!is_kick_ingest("rtmp://live.twitch.tv/app/"));
    }
    #[cfg(windows)]
    #[test]
    fn system_theme_matches_the_registry() {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("AppsUseLightTheme") {
            assert_eq!(system_prefers_dark(), !text.contains("0x1"));
        }
    }

    #[test]
    fn stream_details_load_from_old_files_and_round_trip() {
        let old: Settings =
            serde_json::from_str(r#"{ "destinations": [{ "name": "YouTube" }] }"#).unwrap();
        assert!(old.ask_details);
        assert_eq!(old.game_audio, GameAudio::Ask);
        assert!(old.chat_emotes && old.chat_third_party && old.chat_animate);
        assert_eq!(old.destinations[0].details, StreamDetails::default());
        let mut s = Settings::default();
        s.destinations.push(DestinationConfig {
            details: StreamDetails {
                youtube: Some(crate::youtube::BroadcastDetails {
                    title: "Ranked".into(),
                    latency: crate::youtube::Latency::UltraLow,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        });
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.destinations[0].details, s.destinations[0].details);
    }

    #[test]
    fn youtube_feeds_load_as_horizontal_and_round_trip() {
        let old: Settings = serde_json::from_str(
            r#"{ "destinations": [{ "name": "YouTube", "stream": { "service": "you_tube" } }] }"#,
        )
        .unwrap();
        assert_eq!(old.destinations[0].youtube_feed, YouTubeFeed::Horizontal);
        assert!(!old.destinations[0].is_vertical_feed());

        let mut s = Settings::default();
        let mut vertical = DestinationConfig {
            youtube_feed: YouTubeFeed::Vertical,
            ..Default::default()
        };
        // Only a YouTube destination can be a vertical feed.
        assert!(!vertical.is_vertical_feed());
        vertical.stream.service = estream_media::Service::YouTube;
        assert!(vertical.is_vertical_feed());
        s.destinations.push(vertical);
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""youtube_feed":"vertical""#));
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert!(back.destinations[0].is_vertical_feed());
    }

    #[test]
    fn hidden_youtube_announcements_are_skipped_by_default() {
        let old: Settings =
            serde_json::from_str(r#"{ "share": { "template": "{links}", "webhooks": [] } }"#)
                .unwrap();
        assert!(old.share.skip_hidden_youtube);
        let off: Settings =
            serde_json::from_str(r#"{ "share": { "skip_hidden_youtube": false } }"#).unwrap();
        assert!(!off.share.skip_hidden_youtube);
    }

    #[test]
    fn setup_details_are_kept_per_setup() {
        let old: Settings =
            serde_json::from_str(r#"{ "destinations": [{ "name": "Kick" }] }"#).unwrap();
        assert!(old.destinations[0].setup_sets.is_empty());

        let kick = |title: &str| crate::kick::ChannelDetails {
            title: title.into(),
            category_id: 1,
            category: "Game".into(),
        };
        let twitch = crate::twitch::ChannelDetails {
            title: "Apex with friends".into(),
            ..Default::default()
        };
        let mut s = Settings::default();
        s.destinations.push(DestinationConfig::default());
        let d = &mut s.destinations[0];
        d.keep_setup_details(
            "Apex",
            DEFAULT_SET,
            StreamDetails {
                kick: Some(kick("Apex with friends")),
                twitch: Some(twitch.clone()),
                ..Default::default()
            },
        );
        d.keep_setup_details(
            "PUBG",
            DEFAULT_SET,
            StreamDetails {
                kick: Some(kick("PUBG squads")),
                ..Default::default()
            },
        );
        // Saving one platform keeps the setup's others.
        d.keep_setup_details(
            "Apex",
            DEFAULT_SET,
            StreamDetails {
                kick: Some(kick("Apex ranked")),
                ..Default::default()
            },
        );
        let apex = d.own_details("Apex", DEFAULT_SET);
        assert_eq!(apex.kick, Some(kick("Apex ranked")));
        assert_eq!(apex.twitch, Some(twitch));
        assert_eq!(
            d.own_details("PUBG", DEFAULT_SET).kick,
            Some(kick("PUBG squads"))
        );
        assert_eq!(d.own_details("PUBG", DEFAULT_SET).twitch, None);
        assert_eq!(d.own_details("New", DEFAULT_SET), StreamDetails::default());

        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(
            back.destinations[0].setup_sets,
            s.destinations[0].setup_sets
        );

        s.rename_setup_details("PUBG", "PUBG squads");
        assert_eq!(
            s.destinations[0]
                .own_details("PUBG squads", DEFAULT_SET)
                .kick,
            Some(kick("PUBG squads"))
        );
        assert_eq!(
            s.destinations[0].own_details("PUBG", DEFAULT_SET),
            StreamDetails::default()
        );
        s.remove_setup_details("Apex");
        assert_eq!(
            s.destinations[0].own_details("Apex", DEFAULT_SET),
            StreamDetails::default()
        );
        assert_eq!(s.destinations[0].setup_sets.len(), 1);
    }

    fn kick_title(title: &str) -> StreamDetails {
        StreamDetails {
            kick: Some(crate::kick::ChannelDetails {
                title: title.into(),
                category_id: 1,
                category: "Game".into(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn old_setup_details_become_the_default_set() {
        let text = r#"{ "destinations": [{ "name": "Kick", "setup_details": {
            "Apex": { "kick": { "title": "Apex ranked", "category_id": 1, "category": "Game" } }
        } }] }"#;
        let mut s: Settings = serde_json::from_str(text).unwrap();
        s.migrate_detail_sets();
        let d = &s.destinations[0];
        assert!(d.setup_details.is_empty());
        assert_eq!(
            d.own_details("Apex", DEFAULT_SET),
            kick_title("Apex ranked")
        );
        assert_eq!(s.set_names("Apex"), vec![DEFAULT_SET.to_owned()]);
        assert_eq!(s.chosen_set("Apex"), DEFAULT_SET);
        // The old field isn't written again.
        let saved = serde_json::to_string(&s).unwrap();
        assert!(!saved.contains("setup_details"));
        assert!(saved.contains("setup_sets"));
    }

    #[test]
    fn named_sets_in_a_setup() {
        let mut s = Settings::default();
        s.destinations.push(DestinationConfig::default());
        // A setup never saved has one set, "Default".
        assert_eq!(s.set_names("Apex"), vec!["Default".to_owned()]);
        assert_eq!(s.chosen_set("Apex"), "Default");
        s.destinations[0].keep_setup_details("Apex", DEFAULT_SET, kick_title("Apex ranked"));

        // Save as new.
        assert_eq!(s.add_set("Apex", "  Wildcard ").unwrap(), "Wildcard");
        s.destinations[0].keep_setup_details("Apex", "Wildcard", kick_title("Wildcard fun"));
        assert_eq!(s.set_names("Apex"), vec!["Default", "Wildcard"]);
        assert_eq!(s.chosen_set("Apex"), "Wildcard");
        assert_eq!(
            s.destinations[0].own_details("Apex", DEFAULT_SET),
            kick_title("Apex ranked")
        );

        // Names are unique, ignoring case, and not empty.
        assert!(s.add_set("Apex", "default").is_err());
        assert!(s.add_set("Apex", "   ").is_err());
        assert!(s.rename_set("Apex", "Wildcard", "DEFAULT").is_err());
        // Renaming to the same name in another case is fine.
        assert_eq!(
            s.rename_set("Apex", "Wildcard", "wildcard").unwrap(),
            "wildcard"
        );

        // Rename keeps the details and the choice.
        s.rename_set("Apex", "wildcard", "Wildcard nights").unwrap();
        assert_eq!(s.chosen_set("Apex"), "Wildcard nights");
        assert_eq!(
            s.destinations[0].own_details("Apex", "Wildcard nights"),
            kick_title("Wildcard fun")
        );

        // Choosing.
        s.choose_set("Apex", "Default");
        assert_eq!(s.chosen_set("Apex"), "Default");
        s.choose_set("Apex", "Nope");
        assert_eq!(s.chosen_set("Apex"), "Default");

        // Delete: the chosen one goes to the first remaining; the last one stays.
        s.choose_set("Apex", "Wildcard nights");
        s.delete_set("Apex", "Wildcard nights").unwrap();
        assert_eq!(s.set_names("Apex"), vec!["Default"]);
        assert_eq!(s.chosen_set("Apex"), "Default");
        assert_eq!(
            s.destinations[0].own_details("Apex", "Wildcard nights"),
            StreamDetails::default()
        );
        assert!(s.delete_set("Apex", "Default").is_err());

        // Setup rename and delete take the sets along.
        s.add_set("Apex", "Ranked").unwrap();
        s.rename_setup_details("Apex", "Apex Legends");
        assert_eq!(s.set_names("Apex Legends"), vec!["Default", "Ranked"]);
        assert_eq!(s.chosen_set("Apex Legends"), "Ranked");
        assert_eq!(s.set_names("Apex"), vec!["Default"]);
        s.remove_setup_details("Apex Legends");
        assert!(s.detail_sets.is_empty());
        assert!(s.destinations[0].setup_sets.is_empty());
    }

    #[test]
    fn round_trip_and_defaults() {
        let s = Settings {
            theme: ThemeMode::Light,
            window: Some(WindowState {
                x: 10,
                y: 20,
                width: 1600,
                height: 900,
                maximized: false,
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
        // Missing fields fall back to defaults.
        let partial: Settings = serde_json::from_str("{\"theme\":\"system\"}").unwrap();
        assert_eq!(partial.theme, ThemeMode::System);
        assert!(partial.snapping);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("#6c8cff"), Some((0x6c, 0x8c, 0xff)));
        assert_eq!(parse_hex("zzz"), None);
    }

    #[test]
    fn stream_key_is_encrypted_on_disk() {
        let dir = std::env::temp_dir().join(format!("estream-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        let mut d = DestinationConfig::default();
        d.stream.server = "rtmp://example.com/app".into();
        d.set_key("live_42_secret");
        s.destinations.push(d);
        s.save(&path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("live_42_secret"), "{text}");
        let loaded = Settings::load(&path);
        if cfg!(windows) {
            assert_eq!(loaded.destinations[0].stream.key, "live_42_secret");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn webhook_url_is_encrypted_on_disk() {
        let dir = std::env::temp_dir().join(format!("estream-webhook-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        let url = "https://discord.com/api/webhooks/1/secret_token";
        s.share.webhooks.push(DiscordWebhook::new("My server", url));
        s.save(&path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("secret_token"), "{text}");
        let loaded = Settings::load(&path);
        assert_eq!(loaded.share.webhooks[0].name, "My server");
        assert!(loaded.share.webhooks[0].on_go_live);
        if cfg!(windows) {
            assert_eq!(loaded.share.webhooks[0].url, url);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_without_sharing_get_the_default_template() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.share.template, crate::share::DEFAULT_TEMPLATE);
        assert!(s.share.webhooks.is_empty());
    }

    #[test]
    fn estream_folder_is_adopted_once() {
        let dir = std::env::temp_dir().join(format!("clutch-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let legacy = dir.join("eStream");
        std::fs::create_dir_all(legacy.join("scenes")).unwrap();
        std::fs::write(legacy.join("scenes/Stream.json"), "{}").unwrap();
        let s = Settings {
            last_collection: Some(legacy.join("scenes/Stream.json")),
            ..Settings::default()
        };
        s.save(&legacy.join("settings.json"));

        let paths = Paths {
            root: dir.join("Clutch"),
        };
        assert!(paths.adopt(&legacy).unwrap());
        assert!(!legacy.exists());
        assert!(paths.scenes().join("Stream.json").exists());
        let mut loaded = Settings::load(&paths.settings());
        assert!(loaded.rebase(&legacy, &paths.root));
        assert_eq!(
            loaded.last_collection,
            Some(paths.scenes().join("Stream.json"))
        );

        // Never again once the new folder exists.
        std::fs::create_dir_all(&legacy).unwrap();
        assert!(!paths.adopt(&legacy).unwrap());
        assert!(legacy.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The live panel's checkboxes are the destinations' "included in Go Live" setting: the
    /// choice is saved and is what Go Live starts.
    #[test]
    fn go_live_choice_survives_a_reload() {
        let dir = std::env::temp_dir().join(format!("estream-golive-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // Kick and YouTube Vertical unticked.
        let s = Settings {
            destinations: [
                ("Kick", false),
                ("Twitch", true),
                ("YouTube", true),
                ("YouTube Vertical", false),
            ]
            .iter()
            .map(|(n, on)| DestinationConfig {
                name: (*n).to_owned(),
                enabled: *on,
                ..Default::default()
            })
            .collect(),
            ..Default::default()
        };
        s.save(&path);
        let loaded = Settings::load(&path);
        let picked: Vec<usize> = loaded
            .enabled_destinations()
            .iter()
            .map(|(i, _)| *i)
            .collect();
        assert_eq!(picked, vec![1, 2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_stream_settings_migrate_to_a_destination() {
        let dir = std::env::temp_dir().join(format!("estream-migrate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let protected = crate::secret::protect("old-key");
        let old = serde_json::json!({
            "theme": "dark",
            "stream": { "service": "twitch", "server": "rtmp://live.twitch.tv/app", "bitrate_kbps": 4500 },
            "stream_key_protected": protected,
        });
        std::fs::write(&path, old.to_string()).unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.destinations.len(), 1);
        let d = &s.destinations[0];
        assert_eq!(d.name, "Twitch");
        assert!(d.enabled);
        assert_eq!(d.stream.server, "rtmp://live.twitch.tv/app");
        assert_eq!(d.stream.bitrate_kbps, 4500);
        if cfg!(windows) {
            assert_eq!(d.stream.key, "old-key");
        }
        // Saved in the new format only.
        s.save(&path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"destinations\""));
        assert!(!text.contains("\"stream_key_protected\""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
