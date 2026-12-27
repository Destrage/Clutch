//! What the API needs from the app beyond the engine: studio mode, outputs and players.

use estream_core::{SceneId, SourceId};
use estream_engine::Engine;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Stream,
    Record,
    ReplayBuffer,
    VirtualCam,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputStatus {
    pub active: bool,
    pub reconnecting: bool,
    pub duration: Duration,
    pub bytes: u64,
    pub skipped_frames: u64,
    pub total_frames: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaState {
    None,
    Playing,
    Paused,
    Ended,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaStatus {
    pub state: MediaState,
    pub duration: Option<Duration>,
    pub position: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAction {
    Play,
    Pause,
    Stop,
    Restart,
    Next,
    Previous,
}

/// An answer that comes later (from the network or the GPU), sent once on this channel.
pub type Later = crossbeam_channel::Receiver<Result<serde_json::Value, String>>;

/// A streaming destination, for listing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputInfo {
    pub name: String,
    /// "YouTube", "Twitch", "Kick", "Rumble" or "Custom".
    pub platform: String,
    /// Included in the next Go live.
    pub enabled: bool,
    /// YouTube: "horizontal" or "vertical".
    pub feed: Option<String>,
    /// The canvas it sends, by name.
    pub canvas: String,
    /// "1920 × 1080" as sent.
    pub size: String,
    /// "offline", "connecting", "live" or "reconnecting".
    pub state: String,
    /// What went wrong last, while running.
    pub error: Option<String>,
}

/// What to do with one running destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputAction {
    Start,
    Stop,
    Restart,
}

/// The app side of the API. Implemented by the studio app (and by a fake in tests).
pub trait Studio {
    /// The running engine (`None` while no collection is open).
    fn engine(&self) -> Option<&Engine>;
    fn collection_name(&self) -> String;
    fn record_directory(&self) -> PathBuf;

    fn studio_mode(&self) -> bool;
    fn set_studio_mode(&mut self, enabled: bool);
    /// The Preview scene (studio mode only).
    fn preview_scene(&self) -> Option<SceneId>;
    fn set_preview_scene(&mut self, scene: SceneId) -> Result<(), String>;
    /// Sends the Preview to Program with the current transition.
    fn trigger_studio_transition(&mut self) -> Result<(), String>;

    fn output_status(&self, output: Output) -> OutputStatus;
    /// Starts or stops an output; stopping a recording returns its file.
    fn set_output_active(
        &mut self,
        output: Output,
        active: bool,
    ) -> Result<Option<PathBuf>, String>;
    /// Saves a clip of the replay buffer (the clip hotkey's length). Saving finishes in the
    /// background; the file is reported through [`Studio::last_replay`] once written.
    /// Starts countdown variable `key` for the minutes, or to the local clock time, in
    /// `spec` (`5`, `2.5`, `21:00`).
    fn start_countdown(&mut self, _key: &str, _spec: &str) -> Result<(), String> {
        Err("countdowns aren't available here".into())
    }
    /// Reloads browser source `source`'s page.
    fn reload_source(&mut self, _source: estream_core::SourceId) -> Result<(), String> {
        Err("pages can't be reloaded here".into())
    }
    fn save_replay(&mut self) -> Result<(), String>;
    fn last_replay(&self) -> Option<PathBuf>;
    /// The file of the most recent finished recording.
    fn last_recording(&self) -> Option<PathBuf>;

    /// Playback state of a media source (`None` if it isn't one).
    fn media_status(&self, source: SourceId) -> Option<MediaStatus>;
    fn media_action(&mut self, source: SourceId, action: MediaAction) -> Result<(), String>;
    fn media_seek(&mut self, source: SourceId, position: Duration) -> Result<(), String>;
    /// A source's action button (e.g. a browser source's refresh).
    fn press_input_button(&mut self, source: SourceId, property: &str) -> Result<(), String>;

    /// Machine load for `GetStats`: (CPU %, memory MB, free disk MB on the recording drive).
    fn system_stats(&self) -> Option<(f64, f64, f64)> {
        None
    }

    /// Macro names (obs-websocket "hotkeys").
    fn macro_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Runs the macro with this name.
    fn run_macro(&mut self, name: &str) -> Result<(), String> {
        Err(format!("no macro named “{name}”"))
    }

    /// The names of all setups (scene collections), the open one included.
    fn setups(&self) -> Vec<String> {
        vec![self.collection_name()]
    }

    /// Current health alerts (dropped frames, an overloaded encoder…), worst first.
    fn health_alerts(&self) -> Vec<HealthAlert> {
        Vec::new()
    }

    /// Marks this moment in the current recording (it shows in Clips and the montage scan).
    fn add_marker(&mut self) -> Result<(), String> {
        Err("markers aren't available".into())
    }

    /// Soundboard pad names.
    fn pad_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Plays the soundboard pad with this name (or id), as if it had been clicked.
    fn play_pad(&mut self, pad: &str) -> Result<(), String> {
        Err(format!("no reaction named “{pad}”"))
    }

    /// Stops every soundboard sound and visual.
    fn stop_pads(&mut self) {}

    /// The built-in stream templates.
    fn templates(&self) -> Vec<TemplateInfo> {
        Vec::new()
    }

    /// Adds a template's scenes to the open setup or as a new setup, then sets `values`
    /// (variable name → value) on the variables its pages use. Without `camera` the
    /// template's no-camera layout is used. Returns what was done.
    fn apply_template(
        &mut self,
        _template: &str,
        _target: TemplateTarget,
        _values: &serde_json::Map<String, serde_json::Value>,
        _camera: bool,
    ) -> Result<String, String> {
        Err("templates aren't available here".into())
    }

    /// Viewers on each live destination and in total, and chat messages since the stream
    /// started.
    fn live_numbers(&self) -> Result<serde_json::Value, String> {
        Err("live numbers aren't available here".into())
    }

    /// The latest messages of the combined chat (at most `limit`, oldest first), only those
    /// after `since` (RFC 3339) and from `platform` ("youtube", "twitch", "kick", "rumble") when given.
    fn read_chat(
        &self,
        _limit: usize,
        _since: Option<&str>,
        _platform: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        Err("the chat isn't available here".into())
    }

    /// The latest recordings and clips (at most `limit`, newest first) with their markers.
    fn recordings(&mut self, _limit: usize) -> Result<serde_json::Value, String> {
        Err("recordings aren't available here".into())
    }

    /// The saved settings backups, newest first.
    fn settings_backups(&self) -> Result<serde_json::Value, String> {
        Err("settings backups aren't available here".into())
    }

    /// Saves a backup of the settings named `name`.
    fn backup_settings(&mut self, _name: &str) -> Result<serde_json::Value, String> {
        Err("settings backups aren't available here".into())
    }

    /// Restores the backup named `name` (after backing up the current settings).
    fn restore_settings(&mut self, _name: &str) -> Result<serde_json::Value, String> {
        Err("settings backups aren't available here".into())
    }

    /// The channel variables Clutch keeps (counts, latest supporters…): name, value.
    fn channel_variables(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// While Go live is getting ready (a broadcast being prepared, or the Go live window open
    /// for the user), what is happening; `None` otherwise.
    fn going_live(&self) -> Option<String> {
        None
    }

    /// The streaming destinations.
    fn outputs(&self) -> Vec<OutputInfo> {
        Vec::new()
    }

    /// Turns destination `name` on or off for the next Go live and/or changes its canvas (by
    /// name). Returns what changed.
    fn set_output(
        &mut self,
        name: &str,
        _enabled: Option<bool>,
        _canvas: Option<&str>,
    ) -> Result<String, String> {
        Err(format!("no destination named “{name}”"))
    }

    /// Starts, stops or reconnects one destination; the others keep streaming.
    fn output_action(&mut self, name: &str, _action: OutputAction) -> Result<String, String> {
        Err(format!("no destination named “{name}”"))
    }

    /// The running destinations with what the platforms report (YouTube's broadcast).
    fn live_outputs(&mut self) -> Result<Later, String> {
        Err("outputs aren't available here".into())
    }

    /// The open setup's stream details for `platform` ("youtube", "twitch" or "kick"); while
    /// live, what the platform has now.
    fn stream_details(&mut self, _platform: &str) -> Result<Later, String> {
        Err("stream details aren't available here".into())
    }

    /// Sets some of `platform`'s stream details: saved in the open setup, and sent to the
    /// platform while live.
    fn set_stream_details(
        &mut self,
        _platform: &str,
        _values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<Later, String> {
        Err("stream details aren't available here".into())
    }

    /// A JPEG of canvas `canvas`'s current picture (`None`: the main canvas), at most
    /// `long_side` pixels on its long side: `{ "_image": base64, "canvas", "size" }`.
    fn canvas_image(&mut self, _canvas: Option<&str>, _long_side: u32) -> Result<Later, String> {
        Err("canvas pictures aren't available here".into())
    }
}

/// A built-in stream template, for listing.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub scenes: Vec<String>,
    /// The variables its pages show: (name, type, label).
    pub variables: Vec<(String, String, String)>,
}

/// Where a template goes.
#[derive(Clone, Debug, PartialEq)]
pub enum TemplateTarget {
    /// Canvases of the open setup, by name (empty: every canvas).
    Canvases(Vec<String>),
    /// A new setup with these canvases.
    NewSetup {
        name: String,
        layout: TemplateLayout,
    },
}

/// The canvases of a new setup made from a template.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TemplateLayout {
    /// 16:9.
    #[default]
    Horizontal,
    /// 9:16.
    Vertical,
    /// A 16:9 and a 9:16 canvas, scene switching linked.
    Both,
    /// 21:9.
    Wide,
}

/// One health alert, as the Stats window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthAlert {
    /// "warning" or "problem".
    pub severity: String,
    pub title: String,
    /// The numbers behind it.
    pub detail: String,
    /// What to do about it.
    pub advice: String,
}
