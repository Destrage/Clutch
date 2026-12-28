//! The Go live window's data: each platform's stream details, loaded and applied on worker
//! threads before the video starts (see `openspec/changes/add-go-live-details`).

use crate::settings::StreamDetails;
use crate::youtube::{Broadcast, BroadcastDetails, Latency, StreamSetup};
use estream_media::Service;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// What the YouTube section shows.
#[derive(Clone, Debug, PartialEq)]
pub struct YouTubeLoaded {
    /// The channel's live and upcoming broadcasts.
    pub broadcasts: Vec<Broadcast>,
    /// Categories a broadcast can use: (id, name).
    pub categories: Vec<(String, String)>,
    /// The form for a new broadcast, pre-filled.
    pub new: BroadcastDetails,
}

/// Loads the YouTube section: a new broadcast starts from `saved`, else the last broadcast.
pub fn load_youtube(
    session: &crate::youtube::Session,
    saved: Option<&BroadcastDetails>,
) -> Result<YouTubeLoaded, String> {
    let broadcasts = session.broadcasts()?;
    let categories = session.categories().unwrap_or_else(|e| {
        tracing::debug!(error = %e, "YouTube categories");
        Vec::new()
    });
    // Latency is Clutch's own setting (Normal until the user picks another): the last broadcast
    // may be one YouTube Studio made with its own latency.
    let new = saved.cloned().unwrap_or_else(|| BroadcastDetails {
        latency: Latency::Normal,
        ..session.last_details()
    });
    Ok(YouTubeLoaded {
        broadcasts,
        categories,
        new,
    })
}

/// YouTube details for a setup that saved none for YouTube but saved a title for another
/// platform (`owns`: the setup's own details on each destination): that title, with the other
/// choices (privacy, category, latency…) as `last` used them, and no description, since the
/// last one described another setup's stream. Without such a title, `None`: the last details
/// are used as before.
fn youtube_from_setup(
    owns: &[StreamDetails],
    last: Option<&BroadcastDetails>,
) -> Option<BroadcastDetails> {
    if owns.iter().any(|o| o.youtube.is_some()) {
        return None; // another YouTube destination has the setup's own: not ours to guess
    }
    let title = owns.iter().find_map(|o| {
        let twitch = o.twitch.as_ref().map(|t| t.title.as_str());
        let kick = o.kick.as_ref().map(|k| k.title.as_str());
        [twitch, kick]
            .into_iter()
            .flatten()
            .map(str::trim)
            .find(|t| !t.is_empty())
            .map(str::to_owned)
    })?;
    Some(BroadcastDetails {
        title,
        description: String::new(),
        ..last.cloned().unwrap_or_default()
    })
}

/// Loads the Twitch section: the channel as it is now, else the saved details.
pub fn load_twitch(
    session: &crate::twitch::Session,
    saved: Option<&crate::twitch::ChannelDetails>,
) -> Result<crate::twitch::ChannelDetails, String> {
    prefill(session.channel_details(), saved)
}

/// Loads the Kick section: the channel as it is now, else the saved details. Kick reports an
/// empty title and no category while the channel is offline, so those count as unknown too.
pub fn load_kick(
    session: &crate::kick::Session,
    saved: Option<&crate::kick::ChannelDetails>,
) -> Result<crate::kick::ChannelDetails, String> {
    match session.channel_details() {
        Ok(d) if d.title.is_empty() && d.category_id == 0 => Ok(saved.cloned().unwrap_or(d)),
        current => prefill(current, saved),
    }
}

/// The channel's current details (they may have changed on the platform since), else the saved
/// ones when the channel can't be read.
fn prefill<T: Clone>(current: Result<T, String>, saved: Option<&T>) -> Result<T, String> {
    current.or_else(|e| {
        tracing::debug!(error = %e, "channel details; using the saved ones");
        saved.cloned().ok_or(e)
    })
}

// ---- The window ----

/// The accounts the window talks to.
#[derive(Clone)]
pub struct Sessions {
    pub youtube: crate::youtube::Session,
    pub twitch: crate::twitch::Session,
    pub kick: crate::kick::Session,
}

impl Sessions {
    /// Whether `service`'s account is connected (its section can be shown).
    pub fn connected(&self, service: Service) -> bool {
        match service {
            Service::YouTube => self.youtube.account().is_some(),
            Service::Twitch => self.twitch.account().is_some(),
            Service::Kick => self.kick.account().is_some(),
            _ => false,
        }
    }
}

/// Twitch's broadcaster languages offered in the window: (code, name).
const LANGUAGES: [(&str, &str); 20] = [
    ("en", "English"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
    ("de", "German"),
    ("fr", "French"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("ru", "Russian"),
    ("hi", "Hindi"),
    ("ar", "Arabic"),
    ("tr", "Turkish"),
    ("pl", "Polish"),
    ("nl", "Dutch"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("id", "Indonesian"),
    ("vi", "Vietnamese"),
    ("other", "Other"),
];

const PRIVACY: [&str; 3] = ["public", "unlisted", "private"];

/// How long typing pauses before a category search runs.
const SEARCH_DELAY: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq)]
pub enum SectionState {
    Loading,
    Ready,
    LoadFailed(String),
    /// Applying the details failed (the form stays editable).
    ApplyFailed(String),
}

/// One platform's form.
#[derive(Clone, Debug)]
pub enum Form {
    YouTube {
        loaded: Option<YouTubeLoaded>,
        /// 0: a new broadcast; n: `loaded.broadcasts[n - 1]`.
        choice: usize,
        details: BroadcastDetails,
    },
    Twitch {
        details: crate::twitch::ChannelDetails,
        results: Vec<(String, String, String)>,
        /// A search waiting for typing to pause: the text and when it was typed.
        search: Option<(String, Instant)>,
        /// The search sent to the platform; its results count only while it's still wanted
        /// (picking a category drops it).
        asked: Option<String>,
        /// What is typed in the search field (kept when the window redraws).
        typed: String,
    },
    Kick {
        details: crate::kick::ChannelDetails,
        results: Vec<(u64, String, String)>,
        search: Option<(String, Instant)>,
        asked: Option<String>,
        /// What is typed in the search field (kept when the window redraws).
        typed: String,
    },
}

impl Form {
    /// The form with its title on one line (see `one_line`).
    fn one_line_title(mut self) -> Self {
        let title = match &mut self {
            Form::YouTube { details, .. } => &mut details.title,
            Form::Twitch { details, .. } => &mut details.title,
            Form::Kick { details, .. } => &mut details.title,
        };
        *title = one_line(title);
        self
    }
}

/// `text` without line breaks (each run of them becomes one space). Platforms take a title on
/// one line, and a pasted or remembered title can still hold a break.
fn one_line(text: &str) -> String {
    if !text.contains(['\n', '\r']) {
        return text.to_owned();
    }
    text.split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// One platform's section: a destination with a connected account.
#[derive(Clone, Debug)]
pub struct Section {
    /// Index into `settings.destinations`.
    pub config: usize,
    pub name: String,
    pub state: SectionState,
    /// "Go live without <platform>" was clicked: not applied, not streamed to.
    pub skipped: bool,
    /// Going live without the window, applying failed (the error is in [`Window::errors`]):
    /// Twitch and Kick stream anyway; YouTube is also `skipped`.
    given_up: bool,
    /// Applying has started at least once.
    tried: bool,
    /// Its details are being applied.
    pub applying: bool,
    /// The destination's stream key (YouTube: which stream the broadcast goes on).
    key: String,
    /// What the form is filled in from: the open setup's details, else the last ones used.
    saved: StreamDetails,
    /// The open setup has its own details for this platform (they win over the channel's and a
    /// waiting broadcast's).
    own: bool,
    pub form: Form,
}

/// A destination whose platform gives a new server and key for a stream (TikTok): the window
/// asks for them, with the last ones filled in.
#[derive(Clone)]
pub struct KeyEntry {
    /// Index into `settings.destinations`.
    pub config: usize,
    pub name: String,
    pub service: Service,
    pub server: String,
    /// The key typed in the window (empty keeps the saved one).
    pub key: String,
    /// A key is saved already.
    pub saved: bool,
    /// What is wrong with what was typed.
    pub problem: Option<&'static str>,
}

/// A common mistake in a pasted server or stream key, in words the user can act on.
pub fn key_problem(service: Option<Service>, key: &str) -> Option<&'static str> {
    let lower = key.to_ascii_lowercase();
    if ["rtmp://", "rtmps://", "srt://", "http://", "https://"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return Some(if service.is_some_and(Service::key_changes) {
            "That's the server address. Paste it under Server, and the stream key here."
        } else {
            "That's the server address, not the stream key. Clutch fills in the server \
             for you, so paste the stream key instead."
        });
    }
    if key.chars().any(char::is_whitespace) {
        return Some(
            "Stream keys have no spaces. Copy the key again with the Copy button on the platform's page.",
        );
    }
    None
}

/// What is wrong with a server pasted from a platform's key page.
pub fn server_problem(server: &str) -> Option<&'static str> {
    let server = server.trim();
    if server.is_empty() {
        return Some(
            "Paste the server address too. It is next to the stream key on the platform's page.",
        );
    }
    let lower = server.to_ascii_lowercase();
    if !(lower.starts_with("rtmp://") || lower.starts_with("rtmps://")) {
        return Some(
            "The server address starts with rtmp:// or rtmps://. Copy it again from the platform's page.",
        );
    }
    None
}

/// What applying a section did.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// One line for a toast ("YouTube: new broadcast …").
    pub message: String,
    /// The YouTube broadcast to open from the toast.
    pub link: Option<String>,
    /// A broadcast Clutch created (deleted again if the stream ends before it goes live).
    pub created: Option<String>,
    /// The chosen broadcast uses another of the channel's streams: switch the destination to it.
    pub switch: Option<StreamSetup>,
    /// What to remember for the destination.
    pub details: StreamDetails,
}

enum Event {
    YouTube(usize, Result<YouTubeLoaded, String>),
    Twitch(usize, Result<crate::twitch::ChannelDetails, String>),
    Kick(usize, Result<crate::kick::ChannelDetails, String>),
    TwitchFound(usize, String, Vec<(String, String, String)>),
    KickFound(usize, String, Vec<(u64, String, String)>),
    Applied(usize, Box<Result<Applied, String>>),
}

/// What the app should do after [`Window::poll`].
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The sections changed: show them again.
    Changed,
    /// Every section that wasn't skipped is applied: go live (or, while live, it's saved).
    Done(Vec<(usize, Applied)>),
}

/// What the window is for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// Before going live, in the window.
    GoLive,
    /// Going live without the window.
    Auto,
    /// Editing the running stream's details.
    Live,
    /// Saving the open setup's details without going live.
    Save,
}

/// The Go live window, or the same work without a window (remembered details).
pub struct Window {
    pub sections: Vec<Section>,
    /// Enabled destinations without a connected account (streamed with their key).
    pub keys_only: Vec<String>,
    /// Before going live: destinations whose server and key may be too old to use again.
    pub keys: Vec<KeyEntry>,
    /// Go live was pressed.
    pressed: bool,
    /// Editing while live (Save, no broadcast choice, no video start).
    pub live: bool,
    /// Only saving the details in the open setup (offline Stream details): nothing is sent to
    /// the platforms, and YouTube's form is the new broadcast's.
    pub saving: bool,
    sessions: Sessions,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    /// Results of the sections applied so far.
    applied: Vec<(usize, Applied)>,
    /// failure doesn't hold the stream back.
    auto: bool,
    /// What failed without the window ("YouTube: …"), for a toast.
    pub errors: Vec<String>,
    /// A YouTube vertical feed streams too: its broadcast needs Vertical canvas → Encoder, which
    /// only YouTube Studio can set.
    vertical: bool,
    /// Destinations (settings index) that stream a canvas taller than it is wide.
    portrait: Vec<usize>,
    /// The YouTube vertical feeds (settings index): left out with the broadcast they belong to.
    vertical_feeds: Vec<usize>,
}

impl Window {
    /// Opens the window for `dests` (settings index, destination) before going live in `setup`,
    /// and starts loading each connected platform's section.
    pub fn open(
        dests: &[(usize, &crate::settings::DestinationConfig)],
        sessions: Sessions,
        setup: &str,
        set: &str,
    ) -> Self {
        Self::start(dests, sessions, setup, set, Mode::GoLive)
    }

    /// The window for editing the running stream's details (the channels as they are now).
    pub fn edit_live(
        dests: &[(usize, &crate::settings::DestinationConfig)],
        sessions: Sessions,
    ) -> Self {
        Self::start(dests, sessions, "", "", Mode::Live)
    }

    /// The window for saving `setup`'s details without going live.
    pub fn saving(
        dests: &[(usize, &crate::settings::DestinationConfig)],
        sessions: Sessions,
        setup: &str,
        set: &str,
    ) -> Self {
        Self::start(dests, sessions, setup, set, Mode::Save)
    }

    /// The same work without the window, with `setup`'s details (else the ones used last):
    /// YouTube gets a broadcast (the one waiting on the key, else a new one), and Twitch and
    /// Kick get the saved details if there are any (else they're left as they are).
    pub fn remembered(
        dests: &[(usize, &crate::settings::DestinationConfig)],
        sessions: Sessions,
        setup: &str,
        set: &str,
    ) -> Self {
        Self::start(dests, sessions, setup, set, Mode::Auto)
    }

    fn start(
        dests: &[(usize, &crate::settings::DestinationConfig)],
        sessions: Sessions,
        setup: &str,
        set: &str,
        mode: Mode,
    ) -> Self {
        let (live, auto) = (mode == Mode::Live, mode == Mode::Auto);
        let (tx, rx) = channel();
        let mut window = Self {
            sections: Vec::new(),
            keys_only: Vec::new(),
            keys: Vec::new(),
            pressed: false,
            live,
            saving: mode == Mode::Save,
            sessions,
            tx,
            rx,
            applied: Vec::new(),
            auto,
            errors: Vec::new(),
            vertical: false,
            portrait: Vec::new(),
            vertical_feeds: Vec::new(),
        };
        let mut ready = Vec::new();
        // The setup's own details on every platform, for a YouTube section the setup saved
        // nothing for (see `youtube_from_setup`).
        let setup_owns: Vec<StreamDetails> = if live {
            Vec::new()
        } else {
            dests
                .iter()
                .map(|(_, d)| d.own_details(setup, set))
                .collect()
        };
        for (config, d) in dests {
            let service = d.stream.service;
            // A YouTube vertical feed only sends video: the horizontal feed's section is its
            // broadcast.
            if d.is_vertical_feed() {
                window.vertical = true;
                window.vertical_feeds.push(*config);
                continue;
            }
            if mode == Mode::GoLive && service.key_changes() {
                window.keys.push(KeyEntry {
                    config: *config,
                    name: d.name.clone(),
                    service,
                    server: d.stream.server.clone(),
                    key: String::new(),
                    saved: !d.stream.key.is_empty(),
                    problem: None,
                });
                continue;
            }
            if !window.sessions.connected(service) {
                window.keys_only.push(d.name.clone());
                continue;
            }
            // While live the channels as they are now count; otherwise the setup's own details
            // come first, then the ones used last.
            let own = if live {
                StreamDetails::default()
            } else {
                d.own_details(setup, set)
            };
            let mut saved = own.clone().or(&d.details);
            if service == Service::YouTube
                && own.youtube.is_none()
                && let Some(youtube) = youtube_from_setup(&setup_owns, d.details.youtube.as_ref())
            {
                saved.youtube = Some(youtube);
            }
            let (has_saved, has_own) = match service {
                Service::YouTube => (saved.youtube.is_some(), own.youtube.is_some()),
                Service::Twitch => (saved.twitch.is_some(), own.twitch.is_some()),
                _ => (saved.kick.is_some(), own.kick.is_some()),
            };
            // Twitch and Kick with the setup's own details, and without the window with any saved
            // ones, are used as they are (nothing to load). Without the window and nothing saved,
            // they're left as they are.
            if service != Service::YouTube {
                if auto && !has_saved {
                    continue;
                }
                if auto || has_own {
                    ready.push(window.sections.len());
                }
            }
            let form = match service {
                Service::YouTube => Form::YouTube {
                    loaded: None,
                    choice: 0,
                    details: saved.youtube.clone().unwrap_or_default(),
                },
                Service::Twitch => Form::Twitch {
                    details: saved.twitch.clone().unwrap_or_default(),
                    results: Vec::new(),
                    search: None,
                    asked: None,
                    typed: String::new(),
                },
                _ => Form::Kick {
                    details: saved.kick.clone().unwrap_or_default(),
                    results: Vec::new(),
                    search: None,
                    asked: None,
                    typed: String::new(),
                },
            };
            window.sections.push(Section {
                config: *config,
                name: d.name.clone(),
                state: SectionState::Loading,
                skipped: false,
                given_up: false,
                tried: false,
                applying: false,
                key: d.stream.key.clone(),
                saved,
                own: has_own,
                form,
            });
        }
        for i in 0..window.sections.len() {
            if ready.contains(&i) {
                window.sections[i].state = SectionState::Ready;
            } else {
                let saved = window.sections[i].saved.clone();
                window.load_one(i, saved);
            }
        }
        window
    }

    /// Whether any destination has a connected account or a key to check (else there's nothing
    /// to ask).
    pub fn has_sections(&self) -> bool {
        !self.sections.is_empty() || !self.keys.is_empty()
    }

    /// Checks the servers and keys that were typed; going live (`go`) also needs them to be
    /// there. Returns false when something is wrong, which the window then shows.
    pub fn check_keys(&mut self, go: bool) -> bool {
        for k in &mut self.keys {
            let missing = k.key.is_empty() && !k.saved;
            k.problem = key_problem(Some(k.service), &k.key)
                .or_else(|| {
                    (go || !k.server.trim().is_empty())
                        .then(|| server_problem(&k.server))
                        .flatten()
                })
                .or_else(|| (go && missing).then_some("Paste your stream key to go live."));
        }
        self.keys.iter().all(|k| k.problem.is_none())
    }

    /// Text typed for key entry `i`.
    pub fn key_text(&mut self, i: usize, field: &str, value: &str) {
        if let Some(k) = self.keys.get_mut(i) {
            match field {
                "server" => k.server = value.trim().to_owned(),
                _ => k.key = value.trim().to_owned(),
            }
        }
    }

    /// The key entries as the window shows them.
    pub fn key_rows(&self) -> Vec<crate::ui::DetailsKey> {
        self.keys
            .iter()
            .map(|k| crate::ui::DetailsKey {
                platform: k.service.label().into(),
                name: k.name.clone().into(),
                server: k.server.clone().into(),
                key: k.key.clone().into(),
                saved: k.saved,
                problem: k.problem.unwrap_or_default().into(),
                landscape: k.service.is_portrait() && !self.portrait.contains(&k.config),
            })
            .collect()
    }

    /// (Re)loads section `i` in the background.
    fn load_one(&mut self, i: usize, saved: StreamDetails) {
        let Some(section) = self.sections.get_mut(i) else {
            return;
        };
        section.state = SectionState::Loading;
        let tx = self.tx.clone();
        let sessions = self.sessions.clone();
        let form = section.form.clone();
        spawn("estream-golive-load", move || {
            let event = match form {
                Form::YouTube { .. } => {
                    Event::YouTube(i, load_youtube(&sessions.youtube, saved.youtube.as_ref()))
                }
                Form::Twitch { .. } => {
                    Event::Twitch(i, load_twitch(&sessions.twitch, saved.twitch.as_ref()))
                }
                Form::Kick { .. } => Event::Kick(i, load_kick(&sessions.kick, saved.kick.as_ref())),
            };
            let _ = tx.send(event);
        });
    }

    /// "Try again" on section `i`: reload it if it couldn't load, else apply it again.
    pub fn retry(&mut self, i: usize) {
        match self.sections.get(i).map(|s| s.state.clone()) {
            Some(SectionState::LoadFailed(_)) => {
                let saved = self.form_details(i);
                self.load_one(i, saved);
            }
            Some(SectionState::ApplyFailed(_)) => self.apply_one(i),
            // Refresh: a broadcast made in YouTube Studio meanwhile shows up (and is chosen).
            Some(SectionState::Ready) if matches!(self.sections[i].form, Form::YouTube { .. }) => {
                let saved = self.form_details(i);
                self.load_one(i, saved);
            }
            _ => {}
        }
    }

    /// "Go live without <platform>": section `i` is left out.
    pub fn skip(&mut self, i: usize) {
        if let Some(s) = self.sections.get_mut(i) {
            s.skipped = true;
            s.applying = false;
        }
    }

    /// Settings indices of the skipped destinations (not streamed to). Without the window, a
    /// YouTube broadcast that couldn't be set up takes its vertical feeds with it.
    pub fn skipped(&self) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .sections
            .iter()
            .filter(|s| s.skipped)
            .map(|s| s.config)
            .collect();
        let youtube_left_out = self
            .sections
            .iter()
            .any(|s| s.skipped && s.given_up && matches!(s.form, Form::YouTube { .. }));
        if youtube_left_out {
            out.extend(&self.vertical_feeds);
        }
        out
    }

    /// Whether details are being applied (the button shows it).
    pub fn busy(&self) -> Option<String> {
        let names: Vec<&str> = self
            .sections
            .iter()
            .filter(|s| s.applying)
            .map(|s| platform_name(&s.form))
            .collect();
        (!names.is_empty()).then(|| format!("Setting up {}…", names.join(", ")))
    }

    /// Whether a platform's details are still loading (Go live waits for them).
    pub fn loading(&self) -> bool {
        self.sections
            .iter()
            .any(|s| !s.skipped && matches!(s.state, SectionState::Loading))
    }

    /// Save: the details in each section that has loaded, by settings index, to keep in the
    /// open setup. Sections still loading or that couldn't load are left out, so their saved
    /// details aren't replaced with an empty form.
    pub fn to_save(&self) -> Vec<(usize, StreamDetails)> {
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                !s.skipped && matches!(s.state, SectionState::Ready | SectionState::ApplyFailed(_))
            })
            .map(|(i, s)| (s.config, self.form_details(i)))
            .collect()
    }

    /// The form's current details, as they'd be remembered.
    fn form_details(&self, i: usize) -> StreamDetails {
        let mut saved = StreamDetails::default();
        match self
            .sections
            .get(i)
            .map(|s| s.form.clone().one_line_title())
        {
            Some(Form::YouTube { details, .. }) => saved.youtube = Some(details),
            Some(Form::Twitch { details, .. }) => saved.twitch = Some(details),
            Some(Form::Kick { details, .. }) => saved.kick = Some(details),
            None => {}
        }
        saved
    }

    /// A set of details was chosen: each section takes what `details` (by settings index) has
    /// for its platform; platforms the set has nothing for stay as they are. A YouTube
    /// broadcast that is already chosen keeps how it runs (latency, auto-start), as a waiting
    /// broadcast does when the window opens; a new broadcast takes the set's whole form.
    pub fn fill_from(&mut self, details: impl Fn(usize) -> StreamDetails) {
        let live = self.live;
        for s in &mut self.sections {
            let own = details(s.config);
            let mut changed = true;
            match &mut s.form {
                Form::YouTube {
                    details, choice, ..
                } => match &own.youtube {
                    Some(y) if *choice == 0 && !live => *details = y.clone(),
                    Some(y) => *details = with_setup_details(details, y),
                    None => changed = false,
                },
                Form::Twitch {
                    details,
                    results,
                    search,
                    asked,
                    typed,
                } => match &own.twitch {
                    Some(t) => {
                        *details = t.clone();
                        results.clear();
                        (*search, *asked) = (None, None);
                        typed.clear();
                    }
                    None => changed = false,
                },
                Form::Kick {
                    details,
                    results,
                    search,
                    asked,
                    typed,
                } => match &own.kick {
                    Some(k) => {
                        *details = k.clone();
                        results.clear();
                        (*search, *asked) = (None, None);
                        typed.clear();
                    }
                    None => changed = false,
                },
            }
            if changed {
                s.saved = own.or(&s.saved);
                s.own = true;
            }
        }
    }

    // ---- Editing ----

    /// A text field changed: "title", "description", "tags" or "category-search".
    pub fn text(&mut self, i: usize, field: &str, value: &str) {
        let Some(s) = self.sections.get_mut(i) else {
            return;
        };
        match (&mut s.form, field) {
            (Form::YouTube { details, .. }, "title") => details.title = one_line(value),
            (Form::YouTube { details, .. }, "description") => {
                details.description = value.to_owned();
            }
            (Form::Twitch { details, .. }, "title") => details.title = one_line(value),
            (Form::Kick { details, .. }, "title") => details.title = one_line(value),
            (Form::Twitch { details, .. }, "tags") => details.tags = split_tags(value),
            (
                Form::Twitch { search, typed, .. } | Form::Kick { search, typed, .. },
                "category-search",
            ) => {
                *typed = value.to_owned();
                *search = Some((value.to_owned(), Instant::now()));
            }
            _ => {}
        }
    }

    /// Sets (or with `None` removes) section `i`'s YouTube thumbnail: a path Clutch keeps (see
    /// `crate::thumbnail`).
    pub fn set_thumbnail(&mut self, i: usize, path: Option<std::path::PathBuf>) {
        if let Some(Section {
            form: Form::YouTube { details, .. },
            ..
        }) = self.sections.get_mut(i)
        {
            details.thumbnail = path;
        }
    }

    /// A switch changed: "kids", "auto-start" or "auto-stop" (YouTube).
    pub fn flag(&mut self, i: usize, field: &str, value: bool) {
        if let Some(Section {
            form: Form::YouTube { details, .. },
            ..
        }) = self.sections.get_mut(i)
        {
            match field {
                "kids" => details.made_for_kids = value,
                "auto-start" => details.auto_start = value,
                "auto-stop" => details.auto_stop = value,
                _ => {}
            }
        }
    }

    /// A list choice changed: "broadcast", "privacy", "category", "latency" or "language".
    pub fn choose(&mut self, i: usize, field: &str, index: i32) {
        let Some(s) = self.sections.get_mut(i) else {
            return;
        };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        match (&mut s.form, field) {
            (
                Form::YouTube {
                    loaded: Some(loaded),
                    choice,
                    details,
                },
                "broadcast",
            ) => {
                // The thumbnail is the window's choice, whichever broadcast gets it.
                let thumbnail = details.thumbnail.take();
                if index == 0 {
                    *details = loaded.new.clone();
                } else if let Some(b) = loaded.broadcasts.get(index - 1) {
                    // The latency picked here stays on a broadcast that hasn't started.
                    let latency = details.latency;
                    *details = b.details.clone();
                    if can_edit(b) {
                        details.latency = latency;
                    }
                } else {
                    details.thumbnail = thumbnail;
                    return;
                }
                details.thumbnail = thumbnail;
                *choice = index;
            }
            (Form::YouTube { details, .. }, "privacy") => {
                if let Some(p) = PRIVACY.get(index) {
                    details.privacy = (*p).to_owned();
                }
            }
            (
                Form::YouTube {
                    details, loaded, ..
                },
                "category",
            ) => {
                if let Some((id, _)) = loaded.as_ref().and_then(|l| l.categories.get(index)) {
                    details.category = id.clone();
                }
            }
            (Form::YouTube { details, .. }, "latency") => {
                details.latency = match index {
                    1 => Latency::Low,
                    2 => Latency::UltraLow,
                    _ => Latency::Normal,
                };
            }
            (
                Form::Twitch {
                    details,
                    results,
                    search,
                    asked,
                    typed,
                },
                "category",
            ) => {
                if let Some((id, name, _)) = results.get(index) {
                    details.category_id = id.clone();
                    details.category = name.clone();
                    results.clear();
                    (*search, *asked) = (None, None);
                    typed.clear();
                }
            }
            (
                Form::Kick {
                    details,
                    results,
                    search,
                    asked,
                    typed,
                },
                "category",
            ) => {
                if let Some((id, name, _)) = results.get(index) {
                    details.category_id = *id;
                    details.category = name.clone();
                    results.clear();
                    (*search, *asked) = (None, None);
                    typed.clear();
                }
            }
            (Form::Twitch { details, .. }, "language") => {
                if let Some(code) = languages(&details.language).get(index) {
                    details.language = code.0.clone();
                }
            }
            _ => {}
        }
    }

    // ---- For AI assistants (MCP) ----

    /// The first section for `platform` ("youtube", "twitch" or "kick").
    pub fn section_of_platform(&self, platform: &str) -> Option<usize> {
        self.sections
            .iter()
            .position(|s| !s.skipped && platform_name(&s.form).eq_ignore_ascii_case(platform))
    }

    /// Whether this is going live (with the window open, or preparing without it): `Some(true)`
    /// when the user has to confirm in the window.
    pub fn going_live(&self) -> Option<bool> {
        (!self.live && !self.saving).then_some(!self.auto)
    }

    /// Whether section `i` has loaded (and can be filled in and applied).
    pub fn is_ready(&self, i: usize) -> bool {
        matches!(
            self.sections.get(i).map(|s| &s.state),
            Some(SectionState::Ready | SectionState::ApplyFailed(_))
        )
    }

    /// Why section `i` couldn't load, if it couldn't.
    pub fn load_error(&self, i: usize) -> Option<String> {
        match self.sections.get(i).map(|s| &s.state) {
            Some(SectionState::LoadFailed(e)) => Some(e.clone()),
            _ => None,
        }
    }

    /// Why applying section `i` failed, if it did.
    pub fn apply_error(&self, i: usize) -> Option<String> {
        match self.sections.get(i).map(|s| &s.state) {
            Some(SectionState::ApplyFailed(e)) => Some(e.clone()),
            _ => None,
        }
    }

    /// Fills section `i`'s form from an assistant's values (fields as in the
    /// `set_stream_details` tool). A Twitch or Kick category needs a search: its name is
    /// returned, and [`Self::pick_category`] finishes it once the search has run.
    pub fn set_values(
        &mut self,
        i: usize,
        values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<Option<String>, String> {
        use serde_json::Value;
        let text = |key: &str| -> Result<Option<String>, String> {
            match values.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.clone())),
                Some(_) => Err(format!("`{key}` should be text")),
            }
        };
        let Some(s) = self.sections.get_mut(i) else {
            return Err("That platform isn't set up for this stream".into());
        };
        let platform = platform_name(&s.form);
        let allowed: &[&str] = match &s.form {
            Form::YouTube { .. } => &[
                "title",
                "description",
                "category",
                "privacy",
                "made_for_kids",
                "latency",
            ],
            Form::Twitch { .. } => &["title", "category", "tags", "language"],
            Form::Kick { .. } => &["title", "category"],
        };
        if let Some(other) = values.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!(
                "{platform} has no “{other}”. It has: {}",
                allowed.join(", ")
            ));
        }
        let mut search = None;
        match &mut s.form {
            Form::YouTube {
                details, loaded, ..
            } => {
                if let Some(t) = text("title")? {
                    details.title = one_line(&t);
                }
                if let Some(d) = text("description")? {
                    details.description = d;
                }
                if let Some(p) = text("privacy")? {
                    let p = p.to_ascii_lowercase();
                    if !PRIVACY.contains(&p.as_str()) {
                        return Err("`privacy` is public, unlisted or private".into());
                    }
                    details.privacy = p;
                }
                match values.get("made_for_kids") {
                    None | Some(Value::Null) => {}
                    Some(Value::Bool(b)) => details.made_for_kids = *b,
                    Some(_) => return Err("`made_for_kids` should be true or false".into()),
                }
                if let Some(l) = text("latency")? {
                    details.latency = match l.to_ascii_lowercase().replace([' ', '-'], "_").as_str()
                    {
                        "normal" => Latency::Normal,
                        "low" => Latency::Low,
                        "ultra_low" | "ultralow" => Latency::UltraLow,
                        _ => return Err("`latency` is normal, low or ultra_low".into()),
                    };
                }
                if let Some(c) = text("category")? {
                    let categories = loaded
                        .as_ref()
                        .map(|l| l.categories.as_slice())
                        .unwrap_or(&[]);
                    let found = categories
                        .iter()
                        .find(|(_, n)| n.eq_ignore_ascii_case(c.trim()))
                        .ok_or_else(|| {
                            let names: Vec<&str> =
                                categories.iter().map(|(_, n)| n.as_str()).collect();
                            format!(
                                "YouTube has no category “{c}”. Categories: {}",
                                names.join(", ")
                            )
                        })?;
                    details.category = found.0.clone();
                }
            }
            Form::Twitch { details, .. } => {
                if let Some(t) = text("title")? {
                    details.title = one_line(&t);
                }
                match values.get("tags") {
                    None | Some(Value::Null) => {}
                    Some(Value::String(t)) => details.tags = split_tags(t),
                    Some(Value::Array(list)) => {
                        details.tags = list
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                    Some(_) => return Err("`tags` should be a list of words".into()),
                }
                if let Some(l) = text("language")? {
                    let l = l.trim().to_ascii_lowercase();
                    let known = LANGUAGES
                        .iter()
                        .find(|(c, n)| *c == l || n.eq_ignore_ascii_case(&l));
                    details.language = known.map_or(l, |(c, _)| (*c).to_owned());
                }
                search = text("category")?;
            }
            Form::Kick { details, .. } => {
                if let Some(t) = text("title")? {
                    details.title = one_line(&t);
                }
                search = text("category")?;
            }
        }
        if let Some(name) = &search {
            self.text(i, "category-search", name);
        }
        Ok(search)
    }

    /// After [`Self::set_values`] started a category search for `name`: picks the result with
    /// that name, else the first. `None` while the search hasn't answered; `Some(false)` when
    /// it found nothing.
    pub fn pick_category(&mut self, i: usize, name: &str) -> Option<bool> {
        let (results, waiting): (Vec<String>, bool) = match &self.sections.get(i)?.form {
            Form::Twitch {
                results,
                search,
                asked,
                ..
            } => (
                results.iter().map(|(_, n, _)| n.clone()).collect(),
                search.is_some() || asked.is_some(),
            ),
            Form::Kick {
                results,
                search,
                asked,
                ..
            } => (
                results.iter().map(|(_, n, _)| n.clone()).collect(),
                search.is_some() || asked.is_some(),
            ),
            Form::YouTube { .. } => return Some(true),
        };
        if waiting {
            return None;
        }
        if results.is_empty() {
            return Some(false);
        }
        let index = results
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name.trim()))
            .unwrap_or(0);
        self.choose(i, "category", i32::try_from(index).unwrap_or(0));
        Some(true)
    }

    /// What YouTube would refuse in section `i`'s title or description.
    pub fn text_problem(&self, i: usize) -> Option<String> {
        match self.sections.get(i).map(|s| &s.form) {
            Some(Form::YouTube { details, .. }) => youtube_text_problem(details),
            _ => None,
        }
    }

    /// Leaves out every section but `i` (applying then touches only that platform).
    pub fn only(&mut self, i: usize) {
        for (k, s) in self.sections.iter_mut().enumerate() {
            if k != i {
                s.skipped = true;
            }
        }
    }

    /// Section `i`'s details as an assistant reads them.
    pub fn details_json(&self, i: usize) -> serde_json::Value {
        use serde_json::json;
        let Some(s) = self.sections.get(i) else {
            return json!({});
        };
        match &s.form {
            Form::YouTube {
                loaded,
                choice,
                details,
            } => {
                let category = loaded
                    .as_ref()
                    .and_then(|l| l.categories.iter().find(|(id, _)| *id == details.category))
                    .map(|(_, n)| n.clone());
                let broadcast = choice
                    .checked_sub(1)
                    .and_then(|n| loaded.as_ref()?.broadcasts.get(n))
                    .map_or_else(|| "New broadcast".to_owned(), broadcast_label);
                json!({
                    "platform": "youtube",
                    "destination": s.name,
                    "broadcast": broadcast,
                    "title": one_line(&details.title),
                    "description": details.description,
                    "category": category,
                    "privacy": details.privacy,
                    "made_for_kids": details.made_for_kids,
                    "latency": match details.latency {
                        Latency::Normal => "normal",
                        Latency::Low => "low",
                        Latency::UltraLow => "ultra_low",
                    },
                    "thumbnail": if details.thumbnail.is_some() {
                        "Chosen in Clutch: sent to the broadcast when it's set up"
                    } else {
                        "None chosen in Clutch: YouTube picks one from the video"
                    },
                    "vertical_canvas": "Set in YouTube Studio only (YouTube's API has no setting for it). Check it on the broadcast's page in Studio before going live.",
                    "studio_link": self.studio_link(i),
                })
            }
            Form::Twitch { details, .. } => json!({
                "platform": "twitch",
                "destination": s.name,
                "title": one_line(&details.title),
                "category": details.category,
                "tags": details.tags,
                "language": details.language,
            }),
            Form::Kick { details, .. } => json!({
                "platform": "kick",
                "destination": s.name,
                "title": one_line(&details.title),
                "category": details.category,
            }),
        }
    }

    // ---- Background work ----

    /// Runs the category searches whose typing has paused.
    fn search(&mut self) {
        for (i, s) in self.sections.iter_mut().enumerate() {
            let tx = self.tx.clone();
            match &mut s.form {
                Form::Twitch { search, asked, .. } => {
                    if let Some(query) = due(search) {
                        *asked = Some(query.clone());
                        let session = self.sessions.twitch.clone();
                        spawn("estream-golive-search", move || {
                            let found = session.search_categories(&query).unwrap_or_default();
                            let _ = tx.send(Event::TwitchFound(i, query, found));
                        });
                    }
                }
                Form::Kick { search, asked, .. } => {
                    if let Some(query) = due(search) {
                        *asked = Some(query.clone());
                        let session = self.sessions.kick.clone();
                        spawn("estream-golive-search", move || {
                            let found = session.search_categories(&query).unwrap_or_default();
                            let _ = tx.send(Event::KickFound(i, query, found));
                        });
                    }
                }
                Form::YouTube { .. } => {}
            }
        }
    }

    /// Applies every section that isn't skipped. Returns false when a section isn't ready yet.
    pub fn apply(&mut self) -> bool {
        let ready = self.sections.iter().all(|s| {
            s.skipped || matches!(s.state, SectionState::Ready | SectionState::ApplyFailed(_))
        });
        if !ready {
            return false;
        }
        self.pressed = true;
        self.applied.clear();
        for i in 0..self.sections.len() {
            if !self.sections[i].skipped {
                self.apply_one(i);
            }
        }
        true
    }

    fn apply_one(&mut self, i: usize) {
        let Some(s) = self.sections.get_mut(i) else {
            return;
        };
        s.applying = true;
        s.tried = true;
        s.state = SectionState::Ready;
        let tx = self.tx.clone();
        let sessions = self.sessions.clone();
        let (form, live, key) = (s.form.clone().one_line_title(), self.live, s.key.clone());
        // While live, the thumbnail goes again only when it changed here (each costs quota).
        let saved_thumbnail = s.saved.youtube.as_ref().and_then(|d| d.thumbnail.clone());
        let send_thumbnail = match &form {
            Form::YouTube { details, .. } => !live || details.thumbnail != saved_thumbnail,
            _ => false,
        };
        spawn("estream-golive-apply", move || {
            let result = match form {
                Form::YouTube {
                    loaded,
                    choice,
                    details,
                } => {
                    let chosen = choice
                        .checked_sub(1)
                        .and_then(|n| loaded.and_then(|l| l.broadcasts.get(n).cloned()));
                    apply_youtube(
                        &sessions.youtube,
                        chosen,
                        &details,
                        &key,
                        live,
                        send_thumbnail,
                    )
                }
                Form::Twitch { details, .. } => sessions
                    .twitch
                    .set_channel_details(&details)
                    .map(|()| channel_applied("Twitch", &details.title, &details.category))
                    .map(|mut a| {
                        a.details.twitch = Some(details);
                        a
                    }),
                Form::Kick { details, .. } => sessions
                    .kick
                    .set_channel_details(&details)
                    .map(|()| channel_applied("Kick", &details.title, &details.category))
                    .map(|mut a| {
                        a.details.kick = Some(details);
                        a
                    }),
            };
            let _ = tx.send(Event::Applied(i, Box::new(result)));
        });
    }

    /// Takes in the background results and runs due searches.
    pub fn poll(&mut self) -> Option<Outcome> {
        self.search();
        let mut changed = false;
        let (live, saving) = (self.live, self.saving);
        while let Ok(event) = self.rx.try_recv() {
            changed = true;
            match event {
                Event::YouTube(i, result) => self.loaded(i, result, |s, loaded| {
                    // Saving: the setup's details are a new broadcast's.
                    let first = if saving {
                        None
                    } else {
                        first_choice(&loaded.broadcasts, &s.key, live)
                    };
                    let own = s.saved.youtube.clone().filter(|_| s.own);
                    // Clutch's latency (the setup's or the last one used, else Normal), not the
                    // one a waiting broadcast copied in YouTube Studio.
                    let latency = s
                        .saved
                        .youtube
                        .as_ref()
                        .map_or(Latency::Normal, |d| d.latency);
                    if let Form::YouTube {
                        loaded: l,
                        choice,
                        details,
                    } = &mut s.form
                    {
                        *choice = first.map_or(0, |n| n + 1);
                        *details = match first {
                            Some(n) => chosen_details(&loaded.broadcasts[n], own, latency, live),
                            None => loaded.new.clone(),
                        };
                        // YouTube can't say which thumbnail a broadcast has: the setup's own.
                        details.thumbnail =
                            s.saved.youtube.as_ref().and_then(|d| d.thumbnail.clone());
                        *l = Some(loaded);
                    }
                }),
                Event::Twitch(i, result) => self.loaded(i, result, |s, loaded| {
                    if let Form::Twitch { details, .. } = &mut s.form {
                        *details = loaded;
                    }
                }),
                Event::Kick(i, result) => self.loaded(i, result, |s, loaded| {
                    if let Form::Kick { details, .. } = &mut s.form {
                        *details = loaded;
                    }
                }),
                Event::TwitchFound(i, query, found) => {
                    if let Some(Section {
                        form: Form::Twitch { results, asked, .. },
                        ..
                    }) = self.sections.get_mut(i)
                        && asked.as_deref() == Some(query.as_str())
                    {
                        tracing::debug!(%query, n = found.len(), "Twitch categories");
                        *results = found;
                        *asked = None;
                    }
                }
                Event::KickFound(i, query, found) => {
                    if let Some(Section {
                        form: Form::Kick { results, asked, .. },
                        ..
                    }) = self.sections.get_mut(i)
                        && asked.as_deref() == Some(query.as_str())
                    {
                        tracing::debug!(%query, n = found.len(), "Kick categories");
                        *results = found;
                        *asked = None;
                    }
                }
                Event::Applied(i, result) => {
                    let Some(s) = self.sections.get_mut(i) else {
                        continue;
                    };
                    s.applying = false;
                    match *result {
                        Ok(applied) => self.applied.push((s.config, applied)),
                        Err(e) => {
                            tracing::warn!(platform = platform_name(&s.form), error = %e, "stream details not applied");
                            s.state = SectionState::ApplyFailed(e);
                        }
                    }
                }
            }
        }
        if self.auto {
            self.advance_auto();
        }
        // Done once every section is applied, skipped or given up, and Go live was pressed (or
        // there's no window).
        let settled = |s: &Section| {
            s.skipped || s.given_up || self.applied.iter().any(|(c, _)| *c == s.config)
        };
        // Skipping the only sections is an answer too, unless there are still keys to look at.
        let pressed = self.auto
            || self.pressed
            || (self.keys.is_empty() && self.sections.iter().any(|s| s.tried || s.skipped));
        if pressed && self.sections.iter().all(settled) {
            return Some(Outcome::Done(std::mem::take(&mut self.applied)));
        }
        changed.then_some(Outcome::Changed)
    }

    /// Without the window: applies each section once it's loaded. A failure is noted; Twitch
    /// and Kick stream anyway (their channel keeps its details), while YouTube is left out, since
    /// it would go live on a broadcast with YouTube's defaults (title, latency, vertical canvas).
    fn advance_auto(&mut self) {
        for i in 0..self.sections.len() {
            let s = &self.sections[i];
            if s.given_up || s.skipped {
                continue;
            }
            match &s.state {
                SectionState::Ready if !s.tried => self.apply_one(i),
                SectionState::LoadFailed(e) | SectionState::ApplyFailed(e) => {
                    let youtube = matches!(s.form, Form::YouTube { .. });
                    let error = if youtube {
                        format!(
                            "{} left out: {e}. Open Stream details to fix it, then go live on it from the live panel",
                            s.name
                        )
                    } else {
                        format!("{}: {e}", platform_name(&s.form))
                    };
                    self.errors.push(error);
                    let s = &mut self.sections[i];
                    s.given_up = true;
                    if youtube {
                        s.skipped = true;
                    }
                }
                _ => {}
            }
        }
    }

    fn loaded<T>(
        &mut self,
        i: usize,
        result: Result<T, String>,
        fill: impl FnOnce(&mut Section, T),
    ) {
        let Some(s) = self.sections.get_mut(i) else {
            return;
        };
        match result {
            Ok(loaded) => {
                fill(s, loaded);
                s.state = SectionState::Ready;
            }
            Err(e) => s.state = SectionState::LoadFailed(e),
        }
    }

    // ---- Showing ----

    /// The sections for the window.
    /// `image` gives a category picture by address (`None` while it loads).
    pub fn rows(
        &self,
        image: &mut dyn FnMut(&str) -> Option<slint::Image>,
    ) -> Vec<crate::ui::DetailsSection> {
        self.sections
            .iter()
            .filter(|s| !s.skipped)
            .map(|s| row(s, self.live, self.canvas_note(s), image))
            .collect()
    }

    /// Which reminder about YouTube Studio's vertical canvas section `s` shows, if any.
    fn canvas_note(&self, s: &Section) -> Option<CanvasNote> {
        if self.live || !matches!(s.form, Form::YouTube { .. }) {
            return None;
        }
        if self.vertical {
            (!self.saving).then_some(CanvasNote::VerticalFeed)
        } else {
            self.portrait
                .contains(&s.config)
                .then_some(CanvasNote::PortraitCanvas)
        }
    }

    /// Destinations (settings index) that stream a canvas taller than it is wide: their YouTube
    /// sections remind that Studio's vertical canvas stays Off.
    pub fn set_portrait(&mut self, configs: Vec<usize>) {
        self.portrait = configs;
    }

    /// The YouTube Studio page where section `i`'s vertical canvas is set: the chosen
    /// broadcast's, else the Stream page (which makes Studio's own broadcast on the key).
    pub fn studio_link(&self, i: usize) -> Option<String> {
        let Some(Form::YouTube { loaded, choice, .. }) = self.sections.get(i).map(|s| &s.form)
        else {
            return None;
        };
        let chosen = choice
            .checked_sub(1)
            .and_then(|n| loaded.as_ref()?.broadcasts.get(n));
        Some(match chosen {
            Some(b) => format!("https://studio.youtube.com/video/{}/livestreaming", b.id),
            None => {
                let channel = self.sessions.youtube.account().map(|a| a.channel_id);
                match channel.filter(|c| !c.is_empty()) {
                    Some(c) => {
                        format!("https://studio.youtube.com/channel/{c}/livestreaming/stream")
                    }
                    None => "https://studio.youtube.com/".into(),
                }
            }
        })
    }

    /// Maps a row of [`Self::rows`] back to its section index.
    /// The settings index of section `i`'s destination.
    pub fn config_of(&self, i: usize) -> Option<usize> {
        self.sections.get(i).map(|s| s.config)
    }

    /// Destination `config` has a new stream key (got from the account): its section uses it.
    pub fn set_key(&mut self, config: usize, key: &str) {
        for s in self.sections.iter_mut().filter(|s| s.config == config) {
            s.key = key.trim().to_owned();
        }
    }

    pub fn section_of_row(&self, row: i32) -> Option<usize> {
        let row = usize::try_from(row).ok()?;
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.skipped)
            .nth(row)
            .map(|(i, _)| i)
    }
}

/// Whether a broadcast hasn't started yet (its latency and auto-start can still change).
fn can_edit(b: &Broadcast) -> bool {
    matches!(b.status.as_str(), "created" | "ready")
}

/// The form for broadcast `b` as the window opens: a waiting one (as Studio makes, a copy of the
/// last stream's) gets what the setup says viewers see (`own`) and Clutch's `latency`.
fn chosen_details(
    b: &Broadcast,
    own: Option<BroadcastDetails>,
    latency: Latency,
    live: bool,
) -> BroadcastDetails {
    if live || !can_edit(b) {
        return b.details.clone();
    }
    let mut d = match own {
        Some(own) => with_setup_details(&b.details, &own),
        None => b.details.clone(),
    };
    d.latency = latency;
    d
}

/// A waiting broadcast's details with what a setup says viewers see: title, description,
/// privacy, category and made-for-kids. How it runs (latency, auto-start, auto-stop) stays.
fn with_setup_details(broadcast: &BroadcastDetails, setup: &BroadcastDetails) -> BroadcastDetails {
    BroadcastDetails {
        title: setup.title.clone(),
        description: setup.description.clone(),
        privacy: setup.privacy.clone(),
        category: setup.category.clone(),
        made_for_kids: setup.made_for_kids,
        ..broadcast.clone()
    }
}

/// The broadcast the YouTube form starts on (`None`: a new one). While live, the one that's on
/// with this key; before, one waiting on this key (as Studio's Stream page makes), so Clutch
/// doesn't make a second one.
fn first_choice(broadcasts: &[Broadcast], key: &str, live: bool) -> Option<usize> {
    let on_key = |b: &Broadcast| b.stream.as_ref().is_some_and(|(_, s)| s.key == key);
    if live {
        return broadcasts
            .iter()
            .position(|b| b.status == "live" && on_key(b))
            .or_else(|| broadcasts.iter().position(|b| b.status == "live"));
    }
    broadcasts
        .iter()
        .position(|b| b.status != "live" && on_key(b))
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(work) {
        tracing::warn!(error = %e, "couldn't start a Go live worker");
    }
}

/// The search text when typing has paused long enough (and clears it).
fn due(search: &mut Option<(String, Instant)>) -> Option<String> {
    match search {
        Some((_, at)) if at.elapsed() >= SEARCH_DELAY => search.take().map(|(q, _)| q),
        _ => None,
    }
}

fn platform_name(form: &Form) -> &'static str {
    match form {
        Form::YouTube { .. } => "YouTube",
        Form::Twitch { .. } => "Twitch",
        Form::Kick { .. } => "Kick",
    }
}

/// "a, b ,, c" → ["a", "b", "c"].
fn split_tags(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The language list, with `current` added when it isn't one of them.
fn languages(current: &str) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = LANGUAGES
        .iter()
        .map(|(c, n)| ((*c).to_owned(), (*n).to_owned()))
        .collect();
    if !current.is_empty() && !list.iter().any(|(c, _)| c == current) {
        list.push((current.to_owned(), current.to_owned()));
    }
    list
}

fn channel_applied(platform: &str, title: &str, category: &str) -> Applied {
    let category = if category.is_empty() {
        String::new()
    } else {
        format!(" · {category}")
    };
    Applied {
        message: format!("{platform}: \"{title}\"{category}"),
        link: None,
        created: None,
        switch: None,
        details: StreamDetails::default(),
    }
}

/// What YouTube would refuse in a broadcast's title or description, in plain words (YouTube
/// itself only says "invalid").
fn youtube_text_problem(details: &BroadcastDetails) -> Option<String> {
    const TITLE_MAX: usize = 100;
    const DESCRIPTION_MAX: usize = 5000;
    let title = details.title.trim();
    if title.is_empty() {
        return Some("Give the YouTube broadcast a title".into());
    }
    let length = title.chars().count();
    if length > TITLE_MAX {
        return Some(format!(
            "The YouTube title is {length} characters long; YouTube allows {TITLE_MAX}"
        ));
    }
    if title.contains(['<', '>']) {
        return Some("YouTube titles can't contain < or >".into());
    }
    let length = details.description.chars().count();
    if length > DESCRIPTION_MAX {
        return Some(format!(
            "The YouTube description is {length} characters long; YouTube allows {DESCRIPTION_MAX}"
        ));
    }
    if details.description.contains(['<', '>']) {
        return Some("YouTube descriptions can't contain < or >".into());
    }
    None
}

/// Creates or updates the YouTube broadcast and ties it to the destination's stream.
fn apply_youtube(
    session: &crate::youtube::Session,
    chosen: Option<Broadcast>,
    details: &BroadcastDetails,
    key: &str,
    live: bool,
    send_thumbnail: bool,
) -> Result<Applied, String> {
    if let Some(problem) = youtube_text_problem(details) {
        return Err(problem);
    }
    let remembered = StreamDetails {
        youtube: Some(details.clone()),
        ..Default::default()
    };
    let watch = |id: &str| Some(format!("https://www.youtube.com/watch?v={id}"));
    // A refused thumbnail never holds the stream back: it's a note on the result.
    let thumbnail = |id: &str| match details.thumbnail.as_deref().filter(|_| send_thumbnail) {
        Some(path) => match session.set_thumbnail(id, path) {
            Ok(()) => ", with its thumbnail".to_owned(),
            Err(e) => {
                tracing::warn!(error = %e, "YouTube thumbnail not set");
                format!(". Thumbnail not set: {e}")
            }
        },
        None => String::new(),
    };
    match chosen {
        None if live => Err("No YouTube broadcast is live to edit".into()),
        None => {
            let stream = session.stream_id_for_key(key)?;
            let id = session.create_broadcast(details, &stream)?;
            Ok(Applied {
                message: format!(
                    "YouTube: new broadcast \"{}\" ({}){}",
                    details.title,
                    details.privacy,
                    thumbnail(&id)
                ),
                link: watch(&id),
                created: Some(id),
                switch: None,
                details: remembered,
            })
        }
        Some(b) => {
            session.update_broadcast(&b.id, details)?;
            let switch = match &b.stream {
                Some((_, setup)) if setup.key != key => Some(setup.clone()),
                Some(_) => None,
                None => {
                    let stream = session.stream_id_for_key(key)?;
                    session.bind(&b.id, &stream)?;
                    None
                }
            };
            Ok(Applied {
                message: format!(
                    "YouTube: \"{}\" ({}){}",
                    details.title,
                    details.privacy,
                    thumbnail(&b.id)
                ),
                link: watch(&b.id),
                created: None,
                switch,
                details: remembered,
            })
        }
    }
}

/// A section as the window shows it.
fn row(
    s: &Section,
    live: bool,
    note: Option<CanvasNote>,
    image: &mut dyn FnMut(&str) -> Option<slint::Image>,
) -> crate::ui::DetailsSection {
    use slint::{ModelRc, SharedString, VecModel};
    let strings = |items: Vec<String>| {
        ModelRc::new(VecModel::from(
            items
                .into_iter()
                .map(SharedString::from)
                .collect::<Vec<_>>(),
        ))
    };
    let (state, error) = match &s.state {
        SectionState::Loading => (0, String::new()),
        SectionState::Ready => (1, String::new()),
        SectionState::LoadFailed(e) => (2, e.clone()),
        SectionState::ApplyFailed(e) => (3, e.clone()),
    };
    // A YouTube key that isn't one of the account's streams: the window offers to get it.
    let key_fix =
        matches!(s.form, Form::YouTube { .. }) && error.starts_with(crate::youtube::NOT_YOUR_KEY);
    let mut out = crate::ui::DetailsSection {
        name: s.name.clone().into(),
        state,
        key_fix,
        error: error.into(),
        category_index: -1,
        ..Default::default()
    };
    match &s.form {
        Form::YouTube {
            loaded,
            choice,
            details,
        } => {
            out.kind = "youtube".into();
            let mut options = vec!["New broadcast".to_owned()];
            let mut categories = Vec::new();
            let mut locked = false;
            if let Some(l) = loaded {
                options.extend(l.broadcasts.iter().map(broadcast_label));
                categories = l.categories.clone();
                locked = choice
                    .checked_sub(1)
                    .and_then(|n| l.broadcasts.get(n))
                    .is_some_and(|b| !can_edit(b));
            }
            out.broadcasts = strings(options);
            out.broadcast = i32::try_from(*choice).unwrap_or(0);
            out.category_index = categories
                .iter()
                .position(|(id, _)| *id == details.category)
                .and_then(|p| i32::try_from(p).ok())
                .unwrap_or(-1);
            out.categories = strings(categories.into_iter().map(|(_, n)| n).collect());
            out.title = one_line(&details.title).into();
            out.description = details.description.clone().into();
            out.privacy = PRIVACY
                .iter()
                .position(|p| *p == details.privacy)
                .and_then(|p| i32::try_from(p).ok())
                .unwrap_or(0);
            out.kids = details.made_for_kids;
            out.latency = match details.latency {
                Latency::Normal => 0,
                Latency::Low => 1,
                Latency::UltraLow => 2,
            };
            out.auto_start = details.auto_start;
            out.auto_stop = details.auto_stop;
            if let Some(path) = &details.thumbnail {
                out.has_thumbnail = true;
                if let Some(picture) = image(&path.to_string_lossy()) {
                    out.thumbnail = picture;
                }
            }
            out.locked = locked || live;
            if let Some(note) = note {
                out.vertical_note = vertical_note(note, *choice > 0).into();
            }
        }
        Form::Twitch {
            details,
            results,
            typed,
            ..
        } => {
            out.kind = "twitch".into();
            out.title = one_line(&details.title).into();
            out.category = details.category.clone().into();
            out.category_query = typed.clone().into();
            out.categories = strings(results.iter().map(|(_, n, _)| n.clone()).collect());
            out.category_images = images_of(results.iter().map(|(_, _, u)| u.as_str()), image);
            out.tags = details.tags.join(", ").into();
            let langs = languages(&details.language);
            out.language = langs
                .iter()
                .position(|(c, _)| *c == details.language)
                .and_then(|p| i32::try_from(p).ok())
                .unwrap_or(-1);
            out.languages = strings(langs.into_iter().map(|(_, n)| n).collect());
        }
        Form::Kick {
            details,
            results,
            typed,
            ..
        } => {
            out.kind = "kick".into();
            out.title = one_line(&details.title).into();
            out.category = details.category.clone().into();
            out.category_query = typed.clone().into();
            out.categories = strings(results.iter().map(|(_, n, _)| n.clone()).collect());
            out.category_images = images_of(results.iter().map(|(_, _, u)| u.as_str()), image);
        }
    }
    out
}

/// Why a YouTube section reminds about Studio's vertical canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CanvasNote {
    /// A vertical feed streams too: the broadcast needs Vertical canvas → Encoder.
    VerticalFeed,
    /// The picture itself is vertical: Studio's vertical canvas should be Off.
    PortraitCanvas,
}

/// The one step left in YouTube Studio (the API can't set the vertical canvas).
fn vertical_note(note: CanvasNote, chosen: bool) -> &'static str {
    match (note, chosen) {
        (CanvasNote::VerticalFeed, true) => {
            "Vertical feed: in YouTube Studio, set this broadcast's Vertical canvas to Encoder before you go live."
        }
        (CanvasNote::VerticalFeed, false) => {
            "Vertical feed: in YouTube Studio's Stream page, set Vertical canvas to Encoder, then click Refresh and pick that broadcast."
        }
        (CanvasNote::PortraitCanvas, true) => {
            "This stream is vertical: in YouTube Studio, check that this broadcast's Vertical canvas is Off, so YouTube shows your picture as it is."
        }
        (CanvasNote::PortraitCanvas, false) => {
            "This stream is vertical: in YouTube Studio's Stream page, check that Vertical canvas is Off, so YouTube shows your picture as it is."
        }
    }
}

/// The pictures for a list of addresses (empty images while they load).
fn images_of<'a>(
    urls: impl Iterator<Item = &'a str>,
    image: &mut dyn FnMut(&str) -> Option<slint::Image>,
) -> slint::ModelRc<slint::Image> {
    let images: Vec<slint::Image> = urls
        .map(|u| {
            if u.is_empty() {
                slint::Image::default()
            } else {
                image(u).unwrap_or_default()
            }
        })
        .collect();
    slint::ModelRc::new(slint::VecModel::from(images))
}

/// "Ranked · 8:05 PM · public · uses this key" style label for the broadcast list.
fn broadcast_label(b: &Broadcast) -> String {
    let mut parts = vec![if b.details.title.is_empty() {
        "Untitled".to_owned()
    } else {
        b.details.title.clone()
    }];
    if b.status == "live" {
        parts.push("live now".into());
    } else if let Ok(at) = chrono::DateTime::parse_from_rfc3339(&b.scheduled) {
        parts.push(
            at.with_timezone(&chrono::Local)
                .format("%b %-d, %-I:%M %p")
                .to_string(),
        );
    }
    parts.push(b.details.privacy.clone());
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DEFAULT_SET;

    #[test]
    fn the_channel_wins_over_the_saved_details() {
        let saved = "saved".to_owned();
        assert_eq!(
            prefill(Ok("now".to_owned()), Some(&saved)),
            Ok("now".into())
        );
        assert_eq!(
            prefill(Err("offline".into()), Some(&saved)),
            Ok("saved".into())
        );
        assert_eq!(
            prefill::<String>(Err("offline".into()), None),
            Err("offline".into())
        );
    }

    #[test]
    fn tags_are_split_on_commas() {
        assert_eq!(split_tags("a, b ,, c"), vec!["a", "b", "c"]);
        assert!(split_tags("  ").is_empty());
    }

    #[test]
    fn an_unknown_language_is_kept() {
        assert_eq!(languages("en").len(), LANGUAGES.len());
        let more = languages("fi");
        assert_eq!(more.last().unwrap().0, "fi");
    }

    #[test]
    fn searches_wait_for_typing_to_pause() {
        let mut fresh = Some(("gta".to_owned(), Instant::now()));
        assert_eq!(due(&mut fresh), None);
        assert!(fresh.is_some());
        let mut old = Some(("gta".to_owned(), Instant::now() - SEARCH_DELAY));
        assert_eq!(due(&mut old), Some("gta".into()));
        assert!(old.is_none());
    }

    #[test]
    fn the_vertical_note_says_what_to_do_for_the_choice() {
        use super::CanvasNote::{PortraitCanvas, VerticalFeed};
        assert!(
            vertical_note(VerticalFeed, true)
                .contains("this broadcast's Vertical canvas to Encoder")
        );
        assert!(vertical_note(VerticalFeed, false).contains("click Refresh"));
        assert!(vertical_note(PortraitCanvas, true).contains("Vertical canvas is Off"));
        assert!(vertical_note(PortraitCanvas, false).contains("Vertical canvas is Off"));
    }

    #[test]
    fn broadcasts_are_labelled() {
        let b = Broadcast {
            id: "b".into(),
            details: BroadcastDetails {
                title: "Ranked".into(),
                privacy: "unlisted".into(),
                ..Default::default()
            },
            scheduled: String::new(),
            status: "live".into(),
            stream: None,
        };
        assert_eq!(broadcast_label(&b), "Ranked · live now · unlisted");
    }

    /// Kick and Twitch connected (with made-up accounts), YouTube not.
    fn sessions() -> Sessions {
        Sessions {
            youtube: crate::youtube::Session::new(None),
            twitch: crate::twitch::Session::new(Some(Default::default())),
            kick: crate::kick::Session::new(Some(Default::default())),
        }
    }

    fn kick(title: &str, category: &str) -> crate::kick::ChannelDetails {
        crate::kick::ChannelDetails {
            title: title.into(),
            category_id: 7,
            category: category.into(),
        }
    }

    fn kick_destination() -> crate::settings::DestinationConfig {
        let mut d = crate::settings::DestinationConfig::default();
        d.stream.service = Service::Kick;
        d.details.kick = Some(kick("Apex with friends", "Apex Legends"));
        d.keep_setup_details(
            "PUBG",
            DEFAULT_SET,
            StreamDetails {
                kick: Some(kick("PUBG squads", "PUBG: Battlegrounds")),
                ..Default::default()
            },
        );
        d.keep_setup_details(
            "PUBG",
            "Duos",
            StreamDetails {
                kick: Some(kick("PUBG duos", "PUBG: Battlegrounds")),
                ..Default::default()
            },
        );
        d
    }

    fn tiktok_destination(server: &str, key: &str) -> crate::settings::DestinationConfig {
        let mut d = crate::settings::DestinationConfig {
            name: "TikTok".into(),
            enabled: true,
            ..Default::default()
        };
        d.stream.service = Service::TikTok;
        d.stream.server = server.into();
        d.stream.key = key.into();
        d
    }

    #[test]
    fn tiktok_is_asked_for_its_key_before_going_live() {
        let d = tiktok_destination("rtmp://push.example/live", "old");
        let mut w = Window::open(&[(3, &d)], sessions(), "Setup", "");
        assert!(w.has_sections());
        assert!(w.keys_only.is_empty());
        assert!(w.poll().is_none(), "waits for Go live");
        // The saved key is good enough, and a new one is taken.
        assert!(w.check_keys(true));
        w.key_text(0, "key", " new ");
        assert!(w.check_keys(true));
        assert_eq!(w.keys[0].key, "new");
        assert!(w.apply());
        assert_eq!(w.poll(), Some(Outcome::Done(Vec::new())));
        assert!(w.skipped().is_empty());
        // Without the window there is nothing to ask.
        let w = Window::remembered(&[(3, &d)], sessions(), "Setup", "");
        assert!(!w.has_sections());
        assert_eq!(w.keys_only, ["TikTok"]);
    }

    #[test]
    fn mistakes_in_a_tiktok_key_are_named() {
        let d = tiktok_destination("", "");
        let mut w = Window::open(&[(0, &d)], sessions(), "Setup", "");
        assert!(!w.check_keys(true), "nothing filled in");
        assert!(w.check_keys(false), "saving doesn't need it");
        w.key_text(0, "server", "push.example/live");
        assert!(!w.check_keys(false));
        w.key_text(0, "server", "rtmp://push.example/live");
        assert!(!w.check_keys(true), "the key is missing");
        w.key_text(0, "key", "rtmp://push.example/live");
        assert!(!w.check_keys(true), "the server in the key's place");
        w.key_text(0, "key", "abc?expire=1&sign=2");
        assert!(w.check_keys(true));
    }

    #[test]
    fn youtube_titles_it_would_refuse_are_named() {
        let with = |title: &str, description: &str| BroadcastDetails {
            title: title.into(),
            description: description.into(),
            ..Default::default()
        };
        assert_eq!(youtube_text_problem(&with("Ranked", "")), None);
        assert_eq!(youtube_text_problem(&with(&"é".repeat(100), "")), None);
        assert!(
            youtube_text_problem(&with(&"a".repeat(101), ""))
                .unwrap()
                .contains("101 characters long; YouTube allows 100")
        );
        assert!(
            youtube_text_problem(&with("Ranked <3", ""))
                .unwrap()
                .contains("titles can't contain")
        );
        assert!(
            youtube_text_problem(&with("Ranked", "a > b"))
                .unwrap()
                .contains("descriptions can't contain")
        );
        assert!(
            youtube_text_problem(&with("  ", ""))
                .unwrap()
                .contains("a title")
        );
    }

    fn values(v: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn an_assistant_fills_in_the_form_by_name() {
        let d = kick_destination();
        let mut w = Window::saving(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        let i = w.section_of_platform("kick").unwrap();
        assert!(w.is_ready(i));
        assert_eq!(w.section_of_platform("youtube"), None);
        // A title is one line; a field Kick doesn't have is named.
        let search = w
            .set_values(i, &values(serde_json::json!({ "title": "PUBG\nduos" })))
            .unwrap();
        assert_eq!(search, None);
        assert_eq!(kick_form(&w).title, "PUBG duos");
        let e = w
            .set_values(i, &values(serde_json::json!({ "tags": ["fps"] })))
            .unwrap_err();
        assert!(e.contains("Kick has no “tags”"), "{e}");
        // A category is searched for; the result with its name is picked.
        let search = w
            .set_values(
                i,
                &values(serde_json::json!({ "category": "Apex Legends" })),
            )
            .unwrap();
        assert_eq!(search.as_deref(), Some("Apex Legends"));
        assert_eq!(w.pick_category(i, "Apex Legends"), None, "still searching");
        if let Form::Kick {
            results,
            search,
            asked,
            ..
        } = &mut w.sections[i].form
        {
            (*search, *asked) = (None, None);
            *results = vec![
                (1, "Apex Legends Mobile".into(), String::new()),
                (2, "Apex Legends".into(), String::new()),
            ];
        }
        assert_eq!(w.pick_category(i, "apex legends"), Some(true));
        assert_eq!(kick_form(&w).category, "Apex Legends");
        assert_eq!(kick_form(&w).category_id, 2);
        let json = w.details_json(i);
        assert_eq!(json["category"], "Apex Legends");
        assert_eq!(json["title"], "PUBG duos");
    }

    #[test]
    fn the_thumbnail_stays_when_another_broadcast_is_picked() {
        let d = kick_destination();
        let mut w = Window::saving(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        let waiting = Broadcast {
            id: "b1".into(),
            details: BroadcastDetails {
                title: "Waiting".into(),
                ..Default::default()
            },
            scheduled: String::new(),
            status: "ready".into(),
            stream: None,
        };
        w.sections.push(Section {
            config: 1,
            name: "YouTube".into(),
            state: SectionState::Ready,
            skipped: false,
            given_up: false,
            tried: false,
            applying: false,
            key: String::new(),
            saved: StreamDetails::default(),
            own: false,
            form: Form::YouTube {
                loaded: Some(YouTubeLoaded {
                    broadcasts: vec![waiting],
                    categories: Vec::new(),
                    new: BroadcastDetails::default(),
                }),
                choice: 0,
                details: BroadcastDetails::default(),
            },
        });
        let i = w.section_of_platform("youtube").unwrap();
        let thumbnail = |w: &Window| match &w.sections[i].form {
            Form::YouTube { details, .. } => details.thumbnail.clone(),
            _ => None,
        };
        assert_eq!(
            w.details_json(i)["thumbnail"],
            "None chosen in Clutch: YouTube picks one from the video"
        );
        let picked = std::path::PathBuf::from("C:/clutch/thumbnails/1.jpg");
        w.set_thumbnail(i, Some(picked.clone()));
        w.choose(i, "broadcast", 1);
        assert_eq!(
            thumbnail(&w),
            Some(picked.clone()),
            "kept on a waiting broadcast"
        );
        w.choose(i, "broadcast", 0);
        assert_eq!(thumbnail(&w), Some(picked), "and back on a new one");
        assert!(
            w.details_json(i)["thumbnail"]
                .as_str()
                .unwrap()
                .starts_with("Chosen")
        );
        w.set_thumbnail(i, None);
        assert_eq!(thumbnail(&w), None);
    }

    #[test]
    fn an_assistant_sets_youtube_details_and_learns_about_the_vertical_canvas() {
        let d = kick_destination();
        let mut w = Window::saving(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        w.sections.push(Section {
            config: 1,
            name: "YouTube".into(),
            state: SectionState::Ready,
            skipped: false,
            given_up: false,
            tried: false,
            applying: false,
            key: String::new(),
            saved: StreamDetails::default(),
            own: false,
            form: Form::YouTube {
                loaded: Some(YouTubeLoaded {
                    broadcasts: Vec::new(),
                    categories: vec![
                        ("20".into(), "Gaming".into()),
                        ("24".into(), "Entertainment".into()),
                    ],
                    new: BroadcastDetails::default(),
                }),
                choice: 0,
                details: BroadcastDetails::default(),
            },
        });
        let i = w.section_of_platform("youtube").unwrap();
        w.set_values(
            i,
            &values(serde_json::json!({
                "title": "Ranked",
                "category": "gaming",
                "privacy": "Unlisted",
                "latency": "ultra low",
                "made_for_kids": false,
            })),
        )
        .unwrap();
        let json = w.details_json(i);
        assert_eq!(json["category"], "Gaming");
        assert_eq!(json["privacy"], "unlisted");
        assert_eq!(json["latency"], "ultra_low");
        assert_eq!(json["broadcast"], "New broadcast");
        assert!(
            json["vertical_canvas"]
                .as_str()
                .unwrap()
                .contains("YouTube Studio only")
        );
        assert!(
            json["studio_link"]
                .as_str()
                .unwrap()
                .contains("studio.youtube.com")
        );
        let e = w
            .set_values(i, &values(serde_json::json!({ "category": "Cooking" })))
            .unwrap_err();
        assert!(e.contains("Gaming, Entertainment"), "{e}");
        let e = w
            .set_values(i, &values(serde_json::json!({ "privacy": "friends" })))
            .unwrap_err();
        assert!(e.contains("public, unlisted or private"), "{e}");
        w.set_values(i, &values(serde_json::json!({ "title": "x".repeat(120) })))
            .unwrap();
        assert!(w.text_problem(i).unwrap().contains("120 characters"));
        // Only that platform is applied.
        w.only(i);
        assert!(w.sections[0].skipped && !w.sections[i].skipped);
    }

    #[test]
    fn without_the_window_a_failed_youtube_is_left_out_with_its_vertical_feed() {
        let d = kick_destination();
        let mut w = Window::remembered(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        // Kick is applied already (no network in tests); YouTube couldn't load.
        w.sections[0].tried = true;
        w.sections.push(Section {
            config: 1,
            name: "YouTube".into(),
            state: SectionState::LoadFailed(
                "This stream key isn't one of your YouTube streams".into(),
            ),
            skipped: false,
            given_up: false,
            tried: false,
            applying: false,
            key: String::new(),
            saved: StreamDetails::default(),
            own: false,
            form: Form::YouTube {
                loaded: None,
                choice: 0,
                details: BroadcastDetails::default(),
            },
        });
        w.vertical_feeds.push(2);
        w.advance_auto();
        assert_eq!(w.skipped(), vec![1, 2]);
        assert!(w.errors[0].starts_with("YouTube left out: This stream key"));

        // A Kick failure is noted, and Kick streams anyway.
        w.sections[0].state = SectionState::ApplyFailed("Kick said no".into());
        w.advance_auto();
        assert_eq!(w.skipped(), vec![1, 2]);
        assert_eq!(w.errors[1], "Kick: Kick said no");
    }

    fn kick_form(w: &Window) -> crate::kick::ChannelDetails {
        match &w.sections[0].form {
            Form::Kick { details, .. } => details.clone(),
            other => panic!("not Kick: {other:?}"),
        }
    }

    #[test]
    fn the_setup_details_fill_the_window_without_asking_the_channel() {
        let d = kick_destination();
        let w = Window::open(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        assert_eq!(w.sections.len(), 1);
        // Ready at once: the channel (still showing the last game) isn't read.
        assert_eq!(w.sections[0].state, SectionState::Ready);
        assert_eq!(kick_form(&w), kick("PUBG squads", "PUBG: Battlegrounds"));
        assert_eq!(
            w.to_save(),
            vec![(
                0,
                StreamDetails {
                    kick: Some(kick("PUBG squads", "PUBG: Battlegrounds")),
                    ..Default::default()
                }
            )]
        );

        let w = Window::saving(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        assert!(w.saving && !w.live);
        assert_eq!(kick_form(&w), kick("PUBG squads", "PUBG: Battlegrounds"));
    }

    #[test]
    fn without_the_window_the_setup_details_come_first_then_the_last_ones() {
        let d = kick_destination();
        let w = Window::remembered(&[(0, &d)], sessions(), "PUBG", DEFAULT_SET);
        assert_eq!(kick_form(&w), kick("PUBG squads", "PUBG: Battlegrounds"));
        // A setup without its own details uses the ones used last.
        let w = Window::remembered(&[(0, &d)], sessions(), "Apex", DEFAULT_SET);
        assert_eq!(w.sections[0].state, SectionState::Ready);
        assert_eq!(kick_form(&w), kick("Apex with friends", "Apex Legends"));
        // Nothing saved at all: Kick is left as it is.
        let mut empty = kick_destination();
        empty.details = StreamDetails::default();
        empty.setup_sets.clear();
        let w = Window::remembered(&[(0, &empty)], sessions(), "Apex", DEFAULT_SET);
        assert!(!w.has_sections());
    }

    #[test]
    fn the_chosen_set_fills_the_window() {
        let d = kick_destination();
        // Hotkey starts and the window use the chosen set.
        let w = Window::remembered(&[(0, &d)], sessions(), "PUBG", "Duos");
        assert_eq!(kick_form(&w), kick("PUBG duos", "PUBG: Battlegrounds"));
        // Choosing another set in the window fills every section from it.
        let mut w = Window::open(&[(0, &d)], sessions(), "PUBG", "Duos");
        w.fill_from(|i| d.own_details(if i == 0 { "PUBG" } else { "" }, DEFAULT_SET));
        assert_eq!(kick_form(&w), kick("PUBG squads", "PUBG: Battlegrounds"));
        // A set without details for the platform leaves it as it is.
        w.fill_from(|_| StreamDetails::default());
        assert_eq!(kick_form(&w), kick("PUBG squads", "PUBG: Battlegrounds"));
    }

    #[test]
    fn a_waiting_broadcast_gets_clutchs_latency() {
        let studio = Broadcast {
            id: "b".into(),
            details: BroadcastDetails {
                title: "Copied by Studio".into(),
                latency: Latency::UltraLow,
                ..Default::default()
            },
            scheduled: String::new(),
            status: "ready".into(),
            stream: None,
        };
        let d = chosen_details(&studio, None, Latency::Normal, false);
        assert_eq!(d.latency, Latency::Normal);
        assert_eq!(d.title, "Copied by Studio");
        // While live it can't change: the broadcast's own stays.
        let mut on = studio.clone();
        on.status = "live".into();
        assert_eq!(
            chosen_details(&on, None, Latency::Normal, true).latency,
            Latency::UltraLow
        );
    }

    #[test]
    fn a_waiting_broadcast_gets_what_the_setup_says_viewers_see() {
        let waiting = BroadcastDetails {
            title: "Apex with friends".into(),
            description: "Apex".into(),
            latency: Latency::UltraLow,
            auto_start: false,
            ..Default::default()
        };
        let setup = BroadcastDetails {
            title: "PUBG squads".into(),
            description: "PUBG".into(),
            privacy: "unlisted".into(),
            category: "20".into(),
            ..Default::default()
        };
        let both = with_setup_details(&waiting, &setup);
        assert_eq!(both.title, "PUBG squads");
        assert_eq!(both.description, "PUBG");
        assert_eq!(both.privacy, "unlisted");
        assert_eq!(both.category, "20");
        // How it runs is the broadcast's.
        assert_eq!(both.latency, Latency::UltraLow);
        assert!(!both.auto_start);
    }
}

#[cfg(test)]
mod setup_title_tests {
    use super::*;

    fn kick(title: &str) -> StreamDetails {
        StreamDetails {
            kick: Some(crate::kick::ChannelDetails {
                title: title.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn youtube_takes_the_setups_title_from_another_platform() {
        let last = BroadcastDetails {
            title: "Apex Legends with Friends".into(),
            description: "#apexlegends".into(),
            privacy: "unlisted".into(),
            category: "20".into(),
            latency: Latency::UltraLow,
            ..Default::default()
        };
        let owns = [
            StreamDetails::default(),
            kick("  This game is so realistic.. "),
        ];
        let got = youtube_from_setup(&owns, Some(&last)).unwrap();
        assert_eq!(got.title, "This game is so realistic..");
        assert_eq!(
            got.description, "",
            "the last description was another stream's"
        );
        // The rest is as used last.
        assert_eq!(got.privacy, "unlisted");
        assert_eq!(got.category, "20");
        assert_eq!(got.latency, Latency::UltraLow);
    }

    #[test]
    fn without_a_setup_title_the_last_details_stay() {
        assert_eq!(
            youtube_from_setup(&[StreamDetails::default(), kick(" ")], None),
            None
        );
        let own_youtube = StreamDetails {
            youtube: Some(BroadcastDetails::default()),
            ..kick("Kick title")
        };
        assert_eq!(youtube_from_setup(&[own_youtube], None), None);
    }
}

#[cfg(test)]
mod one_line_tests {
    use super::*;

    #[test]
    fn a_title_keeps_to_one_line() {
        assert_eq!(one_line("Apex with friends"), "Apex with friends");
        assert_eq!(
            one_line("First time playing Wattson.\r\n\nTips welcome "),
            "First time playing Wattson. Tips welcome"
        );
        let form = Form::Kick {
            details: crate::kick::ChannelDetails {
                title: "a\nb".into(),
                ..Default::default()
            },
            results: Vec::new(),
            search: None,
            asked: None,
            typed: String::new(),
        }
        .one_line_title();
        assert!(matches!(form, Form::Kick { details, .. } if details.title == "a b"));
    }
}
