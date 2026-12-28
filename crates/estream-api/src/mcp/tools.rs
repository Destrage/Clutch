//! The tools Clutch offers AI assistants. They run on the app thread (from [`super::Mcp::tick`]);
//! every change goes through the engine's command bus or the same [`Studio`] call the UI uses,
//! so undo, remote clients and the studio see it as they would a click.
//!
//! Results are short JSON with names (not only ids), shaped for a model to read. Nothing here
//! returns source settings, stream keys, account tokens or passwords.

use crate::studio::{Later, Output, OutputAction, Studio};
use estream_engine::{Command, Engine, ItemPatch};
use estream_project::{ItemContent, Project, Scene, SceneItem, SourceDef};
use serde_json::{Value, json};
use std::sync::atomic::Ordering::Relaxed;

/// Where the user allows outputs from assistants (used in refusals).
pub const ALLOW_OUTPUTS_HINT: &str = "Going live and stopping outputs from an AI assistant is off. \
     The user can allow it in Clutch: Settings → Remote control → AI assistants → \
     Allow going live and stopping outputs.";

struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    /// JSON schema properties and the required ones.
    params: fn() -> (Value, &'static [&'static str]),
    read_only: bool,
    /// Ends something the user may not want ended, or goes live.
    destructive: bool,
}

fn none() -> (Value, &'static [&'static str]) {
    (json!({}), &[])
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "get_status",
        title: "Studio status",
        description: "What Clutch is doing now: the open setup, each canvas and its scene on air, \
                      whether streaming, recording, the replay buffer and the virtual camera are \
                      on, dropped frames, CPU and current health alerts.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "list_setups",
        title: "List setups",
        description: "The user's setups (one per game or kind of stream) and which one is open.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "list_canvases",
        title: "List canvases",
        description: "The open setup's canvases (output pictures such as 16:9 and 9:16), with size, \
                      frame rate and the scene each one shows.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "list_scenes",
        title: "List scenes",
        description: "Scenes in the open setup, which canvas each belongs to, and which are on air.",
        params: || {
            (
                json!({ "canvas": { "type": "string", "description": "Only scenes of this canvas (name)." } }),
                &[],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "list_sources",
        title: "List sources",
        description: "Sources in a scene (what it shows, top first, with visibility), or every \
                      source in the setup when no scene is given. Sources with sound include \
                      volume and mute.",
        params: || {
            (
                json!({ "scene": { "type": "string", "description": "Scene name. Leave out for all sources." } }),
                &[],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "get_stats",
        title: "Performance stats",
        description: "Frame rate, render time, frames dropped while rendering and encoding, CPU, \
                      memory and free disk space.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "get_health",
        title: "Health alerts",
        description: "Current problems Clutch has noticed (dropped frames, overloaded encoder, \
                      network trouble), each with what to do about it.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "switch_scene",
        title: "Switch scene",
        description: "Puts a scene on air (with the current transition).",
        params: || {
            (
                json!({
                    "scene": { "type": "string", "description": "Scene name." },
                    "canvas": { "type": "string", "description": "Canvas name, when several canvases have a scene with this name." },
                }),
                &["scene"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "set_source_visible",
        title: "Show or hide a source",
        description: "Shows or hides a source in a scene (the scene on air when no scene is given).",
        params: || {
            (
                json!({
                    "source": { "type": "string", "description": "Source name." },
                    "visible": { "type": "boolean" },
                    "scene": { "type": "string", "description": "Scene name. Leave out for the scene on air." },
                }),
                &["source", "visible"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "set_text",
        title: "Set text",
        description: "Changes what a text source says.",
        params: || {
            (
                json!({
                    "source": { "type": "string", "description": "Name of a text source." },
                    "text": { "type": "string" },
                }),
                &["source", "text"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "set_volume",
        title: "Set volume",
        description: "Sets a sound's volume in decibels (0 = unchanged, -6 about half as loud, \
                      -60 nearly silent, up to +20).",
        params: || {
            (
                json!({
                    "source": { "type": "string", "description": "Name of a source with sound." },
                    "volume_db": { "type": "number", "minimum": -100, "maximum": 20 },
                }),
                &["source", "volume_db"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "set_mute",
        title: "Mute or unmute",
        description: "Mutes or unmutes a sound (microphone, game, music…).",
        params: || {
            (
                json!({
                    "source": { "type": "string", "description": "Name of a source with sound." },
                    "muted": { "type": "boolean" },
                }),
                &["source", "muted"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "set_push_to_talk",
        title: "Set push to talk",
        description: "Turns push to talk on or off for a microphone. \"talk\": heard only while \
                      the key is held; \"mute\": silent while it is held; \"off\": always heard. \
                      The key is a name such as V, F13 or Space; the release delay keeps it open \
                      a little after the key is let go (0 to 1000 ms, 200 by default).",
        params: || {
            (
                json!({
                    "source": { "type": "string", "description": "Name of a source with sound." },
                    "mode": { "type": "string", "enum": ["off", "talk", "mute"] },
                    "key": { "type": "string", "description": "Key to hold; keeps the current key when left out." },
                    "release_ms": { "type": "integer", "minimum": 0, "maximum": 1000 },
                }),
                &["source", "mode"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "save_replay",
        title: "Save a clip",
        description: "Saves the last moments from the replay buffer as a clip (the replay buffer \
                      must be running).",
        params: none,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "add_marker",
        title: "Add a marker",
        description: "Marks this moment in the current recording, to find it later in Clips and \
                      montages (a recording must be running).",
        params: none,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "list_sounds",
        title: "List reactions",
        description: "Lists the reactions (soundboard pads) by name.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "play_sound",
        title: "Play a reaction",
        description: "Plays a soundboard pad (its sound, its picture or video on the canvas, or \
                      both), as if the user had clicked it.",
        params: || {
            (
                json!({
                    "pad": { "type": "string", "description": "Pad name, as list_sounds gives it." },
                }),
                &["pad"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "stop_sounds",
        title: "Stop all reactions",
        description: "Stops every reaction sound and visual that is playing.",
        params: none,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "start_recording",
        title: "Start recording",
        description: "Starts recording.",
        params: none,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "stop_recording",
        title: "Stop recording",
        description: "Stops the recording and returns its file. Needs the user's permission in \
                      Clutch's settings.",
        params: none,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "start_streaming",
        title: "Go live",
        description: "Goes live on every enabled destination. Needs the user's permission in \
                      Clutch's settings.",
        params: none,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "stop_streaming",
        title: "End the stream",
        description: "Ends the stream everywhere. Needs the user's permission in Clutch's settings.",
        params: none,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "list_variables",
        title: "List variables",
        description: "The open setup's stream variables (tonight's game, a logo, countdowns…): \
            name, type, value, and each countdown's time left. Sources bound to a variable show \
            its value; text sources can also show {name}.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "set_variable",
        title: "Set variable",
        description: "Sets a stream variable (e.g. game = Apex Legends). Every source bound to it \
            updates at once, on every canvas. The value is read as the variable's type.",
        params: || {
            (
                json!({
                    "name": { "type": "string", "description": "e.g. game" },
                    "value": { "description": "Text, a number, true/false, a color like #ff8800, a file path, one of a choice's options, or a list of lines." },
                }),
                &["name", "value"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "create_variable",
        title: "Create variable",
        description: "Creates a stream variable in the open setup, for sources to be bound to.",
        params: || {
            (
                json!({
                    "name": { "type": "string" },
                    "type": { "type": "string", "enum": ["text", "number", "toggle", "color", "file", "choice", "list", "countdown"] },
                    "value": { "description": "Starting value (empty when not given)." },
                    "options": { "type": "array", "items": { "type": "string" }, "description": "A choice's options." },
                    "shared": { "type": "boolean", "description": "Keep it the same in every setup." },
                }),
                &["name", "type"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "start_countdown",
        title: "Start countdown",
        description: "Starts a countdown variable for some minutes, or to a local clock time. \
            Everything showing it, on every canvas, shows the same time left.",
        params: || {
            (
                json!({
                    "name": { "type": "string", "description": "The countdown's name, e.g. start or brb." },
                    "minutes": { "type": "number", "description": "Minutes to count down (5 when neither is given)." },
                    "until": { "type": "string", "description": "A local time to count to, 24-hour, e.g. 21:00." },
                }),
                &["name"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "stop_countdown",
        title: "Stop countdown",
        description: "Stops a countdown variable.",
        params: || (json!({ "name": { "type": "string" } }), &["name"]),
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "reload_browser_source",
        title: "Reload web page",
        description: "Reloads a web page (browser) source, e.g. after its files changed.",
        params: || {
            (
                json!({ "source": { "type": "string", "description": "Name of a browser source." } }),
                &["source"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "list_templates",
        title: "List templates",
        description: "Lists the built-in stream templates: complete looks with Starting Soon, \
            Live, Be Right Back and Ending scenes, horizontal, vertical and ultrawide. Each lists the \
            variables its pages show (channel, topic, game, accent color, logo…), which \
            apply_template can fill in.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "apply_template",
        title: "Add template scenes",
        description: "Adds a template's four scenes to canvases of the open setup, or makes a \
            new setup from it. The pages are bound to stream variables (made when missing, \
            reused by name), the user's camera, game capture, chat and alerts are placed in \
            their spots, items move between scenes, and the setup's transition becomes the \
            template's. One undo step. `values` sets variables, e.g. \
            { \"channel\": \"Destrage\", \"topic\": \"Ranked grind\" }.",
        params: || {
            (
                json!({
                    "template": { "type": "string", "description": "Name, e.g. Frost, Neon, Arena or Clean." },
                    "canvases": { "type": "array", "items": { "type": "string" }, "description": "Canvases of the open setup to add it to (all when left out)." },
                    "new_setup": { "type": "string", "description": "Make a new setup with this name instead (it is opened)." },
                    "layout": { "type": "string", "enum": ["horizontal", "vertical", "both", "ultrawide"], "description": "The new setup's canvases: 16:9 (when left out), 9:16, one of each, or 21:9." },
                    "values": { "type": "object", "description": "Variable values to set, by name." },
                    "camera": { "type": "boolean", "description": "Place the user's camera (default true). False uses the template's no-camera layout." },
                }),
                &["template"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "list_macros",
        title: "List macros",
        description: "Lists the macros (automation): name, on or off, shared by every setup or \
            kept to this one, trigger types and number of steps.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "get_macro",
        title: "Get macro",
        description: "One macro as the setup file stores it (triggers and steps), with the names \
            of the scenes, sources and reactions its ids point at. Edit it and pass it to \
            save_macro.",
        params: || (json!({ "name": { "type": "string" } }), &["name"]),
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "save_macro",
        title: "Save macro",
        description: "Creates a macro, or replaces the one with the same name. Give it as \
            get_macro returns it; `id` may be left out, and `scene`, `source` and `pad` may be \
            names. Triggers (`type`): hotkey {chord: {ctrl, alt, shift, win, key}}, \
            window_focus {pattern}, interval {seconds}, scene_activated {scene}, \
            output {output: stream|record|replay_buffer|virtual_camera, started}, \
            game_event {game?, event}, countdown_finished {key}, variable_changed {key}. \
            Steps (`type`): switch_scene {scene, cut?}, source_visible and source_mute \
            {source, mode: on|off|toggle}, output {output, mode}, save_replay, \
            save_clip {before, after}, studio_transition, action {id}, play_pad {pad}, \
            stop_sounds, wait {ms}, set_variable {key, value}, start_countdown {key, spec}, \
            stop_countdown {key}, cycle_variable {key, back?}, reload_source {source}, \
            if {when, then, otherwise}. An if's `when` (`type`): \
            variable {key, test: is|is_not|contains|empty|not_empty|more|less|on|off|running|stopped, value}, \
            scene_on_program {scene}, output_running {output}.",
        params: || {
            (
                json!({
                    "macro": { "type": "object", "description": "{ name, enabled, setup_only, triggers: [...], steps: [...] }" },
                }),
                &["macro"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "delete_macro",
        title: "Delete macro",
        description: "Deletes a macro (Undo in Clutch brings it back).",
        params: || (json!({ "name": { "type": "string" } }), &["name"]),
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "run_macro",
        title: "Run macro",
        description: "Runs a macro now, as if its hotkey was pressed.",
        params: || (json!({ "name": { "type": "string" } }), &["name"]),
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "get_transition",
        title: "Get transition",
        description: "The scene transition (one for the whole setup): kind, length, and whether \
            matching items move to their new place, with which ease, and whether the sound \
            fades with the scene change (`sound`: absent = off; `length_ms` absent = same as the \
            transition, 500 ms for a cut).",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "set_transition",
        title: "Set transition",
        description: "Changes the scene transition; parts left out stay. With \
            move_matching on, an item showing the same source in both scenes travels to its \
            new place instead of fading. With fade_sound on, sources only in the old scene fade out \
            and sources only in the new scene fade in; sources in both, and global ones \
            (microphone, desktop audio), carry on. Volume and mute are never changed.",
        params: || {
            (
                json!({
                    "kind": { "description": "cut, fade, fade_to_color, slide, swipe, wipe or stinger; or an object like { \"type\": \"slide\", \"direction\": \"left\" }." },
                    "kind_settings": { "type": "object", "description": "With a kind name: its settings, e.g. { \"direction\": \"up\" }." },
                    "duration_ms": { "type": "integer" },
                    "move_matching": { "type": "boolean" },
                    "ease": { "type": "string", "enum": ["smooth", "spring", "linear"] },
                    "curved": { "type": "boolean", "description": "Moves travel on an arc." },
                    "fade_sound": { "type": "boolean", "description": "Fade the sound with the scene change." },
                    "sound_ms": { "type": "integer", "description": "Sound fade length in ms; 0 = same as the transition (500 ms for a cut)." },
                }),
                &[],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "get_stream_details",
        title: "Stream details",
        description: "What a platform's stream says about itself, for the open setup: title, \
            category and more. YouTube: description, privacy, made_for_kids, latency and the \
            broadcast; Twitch: tags and language. While live, what the platform has now. \
            YouTube's Vertical canvas (Off / Auto / Encoder) can only be set in YouTube Studio; \
            the result gives the Studio link.",
        params: || {
            (
                json!({ "platform": { "type": "string", "enum": ["youtube", "twitch", "kick"] } }),
                &["platform"],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "set_stream_details",
        title: "Set stream details",
        description: "Changes a platform's stream details; parts left out stay. Saved in the open \
            setup for the next Go live; while live, also sent to the platform (needs the user's \
            permission in Clutch's settings). The category is found by name. Refused values say \
            why (for example a YouTube title over 100 characters).",
        params: || {
            (
                json!({
                    "platform": { "type": "string", "enum": ["youtube", "twitch", "kick"] },
                    "title": { "type": "string" },
                    "category": { "type": "string", "description": "Game or category name, e.g. Apex Legends (YouTube: Gaming, Entertainment…)." },
                    "description": { "type": "string", "description": "YouTube only." },
                    "privacy": { "type": "string", "enum": ["public", "unlisted", "private"], "description": "YouTube only." },
                    "made_for_kids": { "type": "boolean", "description": "YouTube only." },
                    "latency": { "type": "string", "enum": ["normal", "low", "ultra_low"], "description": "YouTube only; can't change once the broadcast has started." },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Twitch only." },
                    "language": { "type": "string", "description": "Twitch only: a language code such as en." },
                }),
                &["platform"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "list_outputs",
        title: "List outputs",
        description: "The streaming destinations: platform, whether each is on for the next Go \
            live, YouTube feed (horizontal or vertical), the canvas it sends and its size, and \
            its state (offline, connecting, live, reconnecting).",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "set_output",
        title: "Set output",
        description: "Turns a destination on or off for the next Go live and/or changes the \
            canvas it sends. A destination that is live keeps its canvas until it restarts.",
        params: || {
            (
                json!({
                    "name": { "type": "string", "description": "The destination's name, e.g. YouTube." },
                    "enabled": { "type": "boolean" },
                    "canvas": { "type": "string", "description": "A canvas name, e.g. Vertical." },
                }),
                &["name"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "get_live_outputs",
        title: "What went live",
        description: "Each running destination: state, canvas and size sent, and for YouTube the \
            broadcast id, watch link, title, privacy and latency as YouTube reports them.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "start_output",
        title: "Start one output",
        description: "Goes live on one destination next to any already live, with the setup's \
            stream details. Needs the user's permission in Clutch's settings.",
        params: name_param,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "stop_output",
        title: "Stop one output",
        description: "Ends the stream on one destination; the others keep streaming. Needs the \
            user's permission in Clutch's settings.",
        params: name_param,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "restart_output",
        title: "Restart one output",
        description: "Reconnects one destination; the others keep streaming. Needs the user's \
            permission in Clutch's settings.",
        params: name_param,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "get_canvas_image",
        title: "Canvas picture",
        description: "A still JPEG of what a canvas shows now (the program), without touching \
            the screen. Without a canvas name, the main canvas.",
        params: || {
            (
                json!({
                    "canvas": { "type": "string" },
                    "max_size": { "type": "integer", "description": "Long side in pixels, 160 to 1280 (default 1280)." },
                }),
                &[],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "get_live_numbers",
        title: "Live numbers",
        description: "While live: viewers on each destination and in total, and how many chat \
            messages came in since the stream started. Channel counts (followers, subscribers, \
            likes) are in list_variables under `channel`.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "read_chat",
        title: "Read chat",
        description: "The latest messages of the combined chat (YouTube, Twitch, Kick, Rumble), oldest \
            first, with platform, author, text and time; follows, subs and raids are marked as \
            events. Read only: assistants can't send or moderate.",
        params: || {
            (
                json!({
                    "limit": { "type": "integer", "description": "At most this many (1 to 200, default 50)." },
                    "since": { "type": "string", "description": "Only messages after this time (RFC 3339, e.g. a `time` from an earlier call)." },
                    "platform": { "type": "string", "enum": ["youtube", "twitch", "kick", "rumble"] },
                }),
                &[],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "list_recordings",
        title: "Recordings and clips",
        description: "The latest recordings and clips, newest first: file, size, when made, \
            length where known, and markers (add_marker, game events) with their time in the \
            file, for cutting Shorts.",
        params: || {
            (
                json!({ "limit": { "type": "integer", "description": "At most this many (1 to 100, default 20)." } }),
                &[],
            )
        },
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "reload_browser_sources",
        title: "Reload every web page",
        description: "Reloads every web page (browser) source in the open setup, e.g. when \
            overlays came up blank after switching setups.",
        params: none,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "list_settings_backups",
        title: "Settings backups",
        description: "The saved backups of Clutch's settings (destinations, accounts, hotkeys, \
            audio and the rest), newest first.",
        params: none,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "backup_settings",
        title: "Back up settings",
        description: "Saves a named backup of Clutch's settings, e.g. before changing \
            destinations or stream details. Stream keys and sign-ins stay encrypted.",
        params: || {
            (
                json!({ "name": { "type": "string", "description": "e.g. before golive prep" } }),
                &["name"],
            )
        },
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "restore_settings",
        title: "Restore settings",
        description: "Puts back a settings backup by name. The current settings are backed up \
            first. Refused while live or recording. Needs the user's permission in Clutch's \
            settings.",
        params: || (json!({ "name": { "type": "string" } }), &["name"]),
        read_only: false,
        destructive: true,
    },
];

fn name_param() -> (Value, &'static [&'static str]) {
    (
        json!({ "name": { "type": "string", "description": "The destination's name, e.g. YouTube." } }),
        &["name"],
    )
}

/// The `tools/list` entries.
pub fn definitions() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            let (properties, required) = (t.params)();
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                    "additionalProperties": false,
                },
                "annotations": {
                    "title": t.title,
                    "readOnlyHint": t.read_only,
                    "destructiveHint": t.destructive,
                    "idempotentHint": t.read_only,
                    "openWorldHint": false,
                },
            })
        })
        .collect()
}

pub fn exists(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name)
}

/// Whether the tool changes something (logged as an action).
pub fn changes_state(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name && !t.read_only)
}

type R = Result<Value, String>;

fn engine(studio: &dyn Studio) -> Result<&Engine, String> {
    studio
        .engine()
        .ok_or_else(|| "Clutch has no setup open yet".to_owned())
}

/// The `limit` argument, `default` when not given, kept within 1..=`max`.
fn limit_arg(args: &Value, default: u64, max: u64) -> usize {
    args.get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(default)
        .clamp(1, max) as usize
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("`{key}` (text) is required"))
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn arg_bool(args: &Value, key: &str) -> Result<bool, String> {
    args.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("`{key}` (true or false) is required"))
}

/// "“A”, “B” and “C”", or "none".
fn names<'a>(list: impl IntoIterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = list.into_iter().map(|n| format!("“{n}”")).collect();
    match quoted.split_last() {
        None => "none".into(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

fn ok(message: impl Into<String>) -> R {
    Ok(json!({ "ok": true, "message": message.into() }))
}

fn canvas_name(p: &Project, scene: &Scene) -> String {
    p.canvases
        .iter()
        .find(|c| c.id == scene.canvas)
        .map(|c| c.name.clone())
        .unwrap_or_default()
}

fn on_air(p: &Project, scene: &Scene) -> bool {
    p.canvases
        .iter()
        .any(|c| c.id == scene.canvas && c.active_scene == Some(scene.id))
}

fn find_scene<'p>(p: &'p Project, name: &str, canvas: Option<&str>) -> Result<&'p Scene, String> {
    let canvas_id = match canvas {
        Some(c) => Some(
            p.canvases
                .iter()
                .find(|x| x.name.eq_ignore_ascii_case(c))
                .map(|x| x.id)
                .ok_or_else(|| {
                    format!(
                        "There's no canvas named “{c}”. Canvases: {}.",
                        names(p.canvases.iter().map(|c| c.name.as_str()))
                    )
                })?,
        ),
        None => None,
    };
    let in_canvas = |s: &&Scene| canvas_id.is_none_or(|c| s.canvas == c);
    p.scenes
        .iter()
        .filter(in_canvas)
        .find(|s| s.name == name)
        .or_else(|| {
            p.scenes
                .iter()
                .filter(in_canvas)
                .find(|s| s.name.eq_ignore_ascii_case(name))
        })
        .ok_or_else(|| {
            format!(
                "There's no scene named “{name}”. Scenes: {}.",
                names(p.scenes.iter().filter(in_canvas).map(|s| s.name.as_str()))
            )
        })
}

fn find_source<'p>(p: &'p Project, name: &str) -> Result<&'p SourceDef, String> {
    p.sources
        .iter()
        .find(|s| s.name == name)
        .or_else(|| p.sources.iter().find(|s| s.name.eq_ignore_ascii_case(name)))
        .ok_or_else(|| {
            format!(
                "There's no source named “{name}”. Sources: {}.",
                names(p.sources.iter().map(|s| s.name.as_str()))
            )
        })
}

/// What an item shows: its source's name, or the group's.
fn item_name(p: &Project, item: &SceneItem) -> String {
    match &item.content {
        ItemContent::Source { source } => p
            .source(*source)
            .map(|s| s.name.clone())
            .unwrap_or_default(),
        ItemContent::Group { .. } => item.name.clone().unwrap_or_else(|| "Group".into()),
    }
}

fn kind_name(engine: &Engine, kind: &str) -> String {
    engine
        .registry()
        .get(kind)
        .map_or_else(|| kind.to_owned(), |t| t.name.clone())
}

fn has_audio(engine: &Engine, s: &SourceDef) -> bool {
    engine
        .registry()
        .get(&s.kind)
        .is_some_and(|t| t.has_audio())
}

fn audio_json(s: &SourceDef) -> Value {
    let mut v =
        json!({ "volume_db": (s.audio.volume_db * 10.0).round() / 10.0, "muted": s.audio.muted });
    if let Some(p) = &s.audio.push_to_talk {
        v["push_to_talk"] = talk_json(p);
    }
    v
}

fn talk_json(p: &estream_project::PushToTalk) -> Value {
    json!({
        "mode": match p.mode {
            estream_project::TalkMode::Talk => "talk",
            estream_project::TalkMode::Mute => "mute",
        },
        "key": p.key,
        "release_ms": p.release_ms,
    })
}

fn output_json(studio: &dyn Studio, output: Output) -> Value {
    let s = studio.output_status(output);
    let mut v = json!({ "active": s.active });
    if s.active {
        v["seconds"] = json!(s.duration.as_secs());
        if s.reconnecting {
            v["reconnecting"] = json!(true);
        }
        if s.total_frames > 0 {
            v["dropped_frames"] = json!(s.skipped_frames);
            v["total_frames"] = json!(s.total_frames);
        }
    }
    v
}

fn health_json(studio: &dyn Studio) -> Vec<Value> {
    studio
        .health_alerts()
        .into_iter()
        .map(|a| {
            json!({
                "severity": a.severity,
                "title": a.title,
                "detail": a.detail,
                "advice": a.advice,
            })
        })
        .collect()
}

fn canvases_json(p: &Project) -> Vec<Value> {
    p.canvases
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "size": format!("{} × {}", c.width, c.height),
                "fps": (c.fps.as_f64() * 100.0).round() / 100.0,
                "scene_on_air": c.active_scene.and_then(|s| p.scene(s)).map(|s| s.name.clone()),
                "scenes": p.scenes.iter().filter(|s| s.canvas == c.id).count(),
            })
        })
        .collect()
}

fn stats_json(studio: &dyn Studio) -> R {
    let engine = engine(studio)?;
    let p = engine.snapshot();
    let main = p.canvases.first();
    let output = main.and_then(|c| engine.canvas_output(c.id));
    let (rendered, lagged) = output.map_or((0, 0), |o| {
        (o.stats.rendered.load(Relaxed), o.stats.lagged.load(Relaxed))
    });
    let render_ms = engine
        .video_timings()
        .filter(|t| t.frames > 0)
        .map(|t| (t.total.avg.as_secs_f64() * 1e5).round() / 100.0);
    let (cpu, memory, disk) = studio.system_stats().unwrap_or_default();
    Ok(json!({
        "target_fps": main.map(|c| (c.fps.as_f64() * 100.0).round() / 100.0),
        "render_ms": render_ms,
        "frames_rendered": rendered,
        "frames_dropped_rendering": lagged,
        "stream": output_json(studio, Output::Stream),
        "recording": output_json(studio, Output::Record),
        "cpu_percent": (cpu * 10.0).round() / 10.0,
        "memory_mb": memory.round(),
        "free_disk_mb": disk.round(),
    }))
}

fn set_output(studio: &mut dyn Studio, output: Output, active: bool, what: &str) -> R {
    if studio.output_status(output).active == active {
        return ok(format!(
            "{what} was already {}",
            if active { "on" } else { "off" }
        ));
    }
    let file = studio.set_output_active(output, active)?;
    let mut v = json!({ "ok": true, "message": format!("{what} {}", if active { "started" } else { "stopped" }) });
    if let Some(f) = file {
        v["file"] = json!(f.to_string_lossy());
    }
    Ok(v)
}

fn outputs_json(studio: &dyn Studio) -> Vec<Value> {
    studio
        .outputs()
        .into_iter()
        .map(|o| {
            let mut v = json!({
                "name": o.name,
                "platform": o.platform,
                "enabled": o.enabled,
                "canvas": o.canvas,
                "size": o.size,
                "state": o.state,
            });
            if let Some(feed) = o.feed {
                v["youtube_feed"] = json!(feed);
            }
            if let Some(e) = o.error {
                v["error"] = json!(e);
            }
            v
        })
        .collect()
}

/// The destination called `name` (letter case ignored), by its exact name.
fn find_output(studio: &dyn Studio, name: &str) -> Result<String, String> {
    let outputs = studio.outputs();
    outputs
        .iter()
        .find(|o| o.name == name)
        .or_else(|| outputs.iter().find(|o| o.name.eq_ignore_ascii_case(name)))
        .map(|o| o.name.clone())
        .ok_or_else(|| {
            format!(
                "There's no destination named “{name}”. Destinations: {}.",
                names(outputs.iter().map(|o| o.name.as_str()))
            )
        })
}

fn platform_arg(args: &Value) -> Result<&str, String> {
    match arg_str(args, "platform")? {
        p @ ("youtube" | "twitch" | "kick") => Ok(p),
        other => Err(format!(
            "“{other}” isn't a platform Clutch has details for: use youtube, twitch or kick"
        )),
    }
}

/// A tool's result: ready now, or later from the network or the GPU.
pub enum Answer {
    Now(R),
    Later(Later),
}

/// Runs a tool whose answer may come later. `allow_outputs` is the user's "Allow going live
/// and stopping outputs".
pub fn answer(studio: &mut dyn Studio, name: &str, args: &Value, allow_outputs: bool) -> Answer {
    let empty = json!({});
    let args = if args.is_object() { args } else { &empty };
    let later = match name {
        "get_stream_details" => platform_arg(args).and_then(|p| studio.stream_details(p)),
        "set_stream_details" => (|| {
            let platform = platform_arg(args)?;
            if studio.output_status(Output::Stream).active && !allow_outputs {
                return Err(format!(
                    "Clutch is live, so this would change the stream itself. {ALLOW_OUTPUTS_HINT}"
                ));
            }
            let mut values = args.as_object().cloned().unwrap_or_default();
            values.remove("platform");
            if values.is_empty() {
                return Err("Give at least one detail to change, such as `title`".into());
            }
            studio.set_stream_details(platform, &values)
        })(),
        "get_live_outputs" => studio.live_outputs(),
        "get_canvas_image" => {
            let size = args
                .get("max_size")
                .and_then(Value::as_u64)
                .map_or(1280, |s| s.clamp(160, 1280) as u32);
            studio.canvas_image(opt_str(args, "canvas"), size)
        }
        _ => return Answer::Now(call(studio, name, args, allow_outputs)),
    };
    match later {
        Ok(rx) => Answer::Later(rx),
        Err(e) => Answer::Now(Err(e)),
    }
}

/// Runs a tool. `allow_outputs` is the user's "Allow going live and stopping outputs".
pub fn call(studio: &mut dyn Studio, name: &str, args: &Value, allow_outputs: bool) -> R {
    let empty = json!({});
    let args = if args.is_object() { args } else { &empty };
    match name {
        "get_status" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let mut status = json!({
                "setup": studio.collection_name(),
                "canvases": canvases_json(&p),
                "studio_mode": studio.studio_mode(),
                "streaming": output_json(studio, Output::Stream),
                "recording": output_json(studio, Output::Record),
                "replay_buffer": output_json(studio, Output::ReplayBuffer),
                "virtual_camera": output_json(studio, Output::VirtualCam),
                "health": health_json(studio),
            });
            if studio.studio_mode() {
                status["preview_scene"] = json!(
                    studio
                        .preview_scene()
                        .and_then(|s| p.scene(s))
                        .map(|s| s.name.clone())
                );
            }
            if let Ok(stats) = stats_json(studio) {
                status["cpu_percent"] = stats["cpu_percent"].clone();
                status["frames_dropped_rendering"] = stats["frames_dropped_rendering"].clone();
            }
            Ok(status)
        }
        "list_setups" => Ok(json!({
            "open": studio.collection_name(),
            "setups": studio.setups(),
        })),
        "list_canvases" => {
            let p = engine(studio)?.snapshot();
            Ok(json!({ "canvases": canvases_json(&p) }))
        }
        "list_scenes" => {
            let p = engine(studio)?.snapshot();
            let canvas = match opt_str(args, "canvas") {
                Some(c) => Some(
                    p.canvases
                        .iter()
                        .find(|x| x.name.eq_ignore_ascii_case(c))
                        .ok_or_else(|| {
                            format!(
                                "There's no canvas named “{c}”. Canvases: {}.",
                                names(p.canvases.iter().map(|c| c.name.as_str()))
                            )
                        })?
                        .id,
                ),
                None => None,
            };
            let preview = studio
                .studio_mode()
                .then(|| studio.preview_scene())
                .flatten();
            let scenes: Vec<Value> = p
                .scenes
                .iter()
                .filter(|s| canvas.is_none_or(|c| s.canvas == c))
                .map(|s| {
                    let mut v = json!({
                        "name": s.name,
                        "canvas": canvas_name(&p, s),
                        "on_air": on_air(&p, s),
                    });
                    if preview == Some(s.id) {
                        v["in_preview"] = json!(true);
                    }
                    v
                })
                .collect();
            Ok(json!({ "scenes": scenes }))
        }
        "list_sources" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            if let Some(scene) = opt_str(args, "scene") {
                let scene = find_scene(&p, scene, None)?;
                let mut items = Vec::new();
                fn walk(
                    p: &Project,
                    engine: &Engine,
                    list: &[SceneItem],
                    group: Option<&str>,
                    out: &mut Vec<Value>,
                ) {
                    for item in list {
                        let mut v = json!({
                            "name": item_name(p, item),
                            "visible": item.visible,
                        });
                        if item.locked {
                            v["locked"] = json!(true);
                        }
                        if let Some(g) = group {
                            v["in_group"] = json!(g);
                        }
                        match &item.content {
                            ItemContent::Source { source } => {
                                if let Some(s) = p.source(*source) {
                                    v["kind"] = json!(kind_name(engine, &s.kind));
                                    if has_audio(engine, s) {
                                        v["audio"] = audio_json(s);
                                    }
                                }
                                out.push(v);
                            }
                            ItemContent::Group { items } => {
                                v["kind"] = json!("Group");
                                let name = item_name(p, item);
                                out.push(v);
                                walk(p, engine, items, Some(&name), out);
                            }
                        }
                    }
                }
                walk(&p, engine, &scene.items, None, &mut items);
                Ok(json!({
                    "scene": scene.name,
                    "canvas": canvas_name(&p, scene),
                    "on_air": on_air(&p, scene),
                    "sources_top_first": items,
                }))
            } else {
                let sources: Vec<Value> = p
                    .sources
                    .iter()
                    .map(|s| {
                        let mut v = json!({ "name": s.name, "kind": kind_name(engine, &s.kind) });
                        if has_audio(engine, s) {
                            v["audio"] = audio_json(s);
                        }
                        let mut scenes = Vec::new();
                        for scene in &p.scenes {
                            let mut found = false;
                            scene.walk(&mut |i| {
                                found |= matches!(i.content, ItemContent::Source { source } if source == s.id);
                            });
                            if found {
                                scenes.push(scene.name.clone());
                            }
                        }
                        v["scenes"] = json!(scenes);
                        v
                    })
                    .collect();
                Ok(json!({ "sources": sources }))
            }
        }
        "get_stats" => stats_json(studio),
        "get_health" => {
            let alerts = health_json(studio);
            Ok(json!({
                "healthy": alerts.is_empty(),
                "alerts": alerts,
            }))
        }
        "switch_scene" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let scene = find_scene(&p, arg_str(args, "scene")?, opt_str(args, "canvas"))?;
            engine
                .transition_to(scene.canvas, scene.id, None)
                .map_err(|e| e.to_string())?;
            ok(format!("“{}” is on air", scene.name))
        }
        "set_source_visible" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let name = arg_str(args, "source")?;
            let visible = arg_bool(args, "visible")?;
            let scenes: Vec<&Scene> = match opt_str(args, "scene") {
                Some(s) => vec![find_scene(&p, s, None)?],
                None => p
                    .canvases
                    .iter()
                    .filter_map(|c| c.active_scene.and_then(|s| p.scene(s)))
                    .collect(),
            };
            let mut changed = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for scene in &scenes {
                let mut matches = Vec::new();
                scene.walk(&mut |item| {
                    let n = item_name(&p, item);
                    if n.eq_ignore_ascii_case(name) {
                        matches.push(item.id);
                    } else if !seen.contains(&n) {
                        seen.push(n);
                    }
                });
                for item in matches {
                    engine
                        .execute(Command::UpdateItem {
                            scene: scene.id,
                            item,
                            patch: ItemPatch {
                                visible: Some(visible),
                                ..Default::default()
                            },
                        })
                        .map_err(|e| e.to_string())?;
                    changed.push(scene.name.clone());
                }
            }
            if changed.is_empty() {
                return Err(format!(
                    "“{name}” isn't in {}. Sources there: {}.",
                    names(scenes.iter().map(|s| s.name.as_str())),
                    names(seen.iter().map(String::as_str))
                ));
            }
            changed.dedup();
            ok(format!(
                "“{name}” is {} in {}",
                if visible { "shown" } else { "hidden" },
                names(changed.iter().map(String::as_str))
            ))
        }
        "set_text" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let s = find_source(&p, arg_str(args, "source")?)?;
            if s.kind != "text" {
                return Err(format!(
                    "“{}” isn't a text source. Text sources: {}.",
                    s.name,
                    names(
                        p.sources
                            .iter()
                            .filter(|s| s.kind == "text")
                            .map(|s| s.name.as_str())
                    )
                ));
            }
            let text = arg_str(args, "text")?;
            let mut settings = s.settings.as_object().cloned().unwrap_or_default();
            settings.insert("text".into(), json!(text));
            engine
                .execute(Command::SetSourceSettings {
                    source: s.id,
                    settings: Value::Object(settings),
                })
                .map_err(|e| e.to_string())?;
            ok(format!("“{}” now says “{text}”", s.name))
        }
        "set_volume" | "set_mute" => {
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let s = find_source(&p, arg_str(args, "source")?)?;
            if !has_audio(engine, s) {
                return Err(format!(
                    "“{}” has no sound. Sources with sound: {}.",
                    s.name,
                    names(
                        p.sources
                            .iter()
                            .filter(|s| has_audio(engine, s))
                            .map(|s| s.name.as_str())
                    )
                ));
            }
            let mut audio = s.audio.clone();
            let message = if name == "set_volume" {
                let db = args
                    .get("volume_db")
                    .and_then(Value::as_f64)
                    .ok_or("`volume_db` (a number) is required")?;
                if !(-100.0..=20.0).contains(&db) {
                    return Err("`volume_db` must be between -100 and 20".into());
                }
                audio.volume_db = db as f32;
                format!("“{}” is at {db:.1} dB", s.name)
            } else {
                audio.muted = arg_bool(args, "muted")?;
                format!(
                    "“{}” is {}",
                    s.name,
                    if audio.muted { "muted" } else { "unmuted" }
                )
            };
            engine
                .execute(Command::UpdateSourceAudio {
                    source: s.id,
                    audio,
                })
                .map_err(|e| e.to_string())?;
            ok(message)
        }
        "set_push_to_talk" => {
            use estream_project::{PushToTalk, TalkMode};
            let engine = engine(studio)?;
            let p = engine.snapshot();
            let s = find_source(&p, arg_str(args, "source")?)?;
            if !has_audio(engine, s) {
                return Err(format!("“{}” has no sound.", s.name));
            }
            let mut audio = s.audio.clone();
            let mode = match arg_str(args, "mode")? {
                "off" => None,
                "talk" => Some(TalkMode::Talk),
                "mute" => Some(TalkMode::Mute),
                other => return Err(format!("`mode` must be off, talk or mute, not “{other}”")),
            };
            let message = match mode {
                None => {
                    audio.push_to_talk = None;
                    format!("Push to talk is off for “{}”", s.name)
                }
                Some(mode) => {
                    let talk = audio.push_to_talk.get_or_insert_with(PushToTalk::default);
                    talk.mode = mode;
                    if let Some(key) = opt_str(args, "key").map(str::trim) {
                        if key.is_empty() || key.len() > 16 || key.contains(['+', ' ']) {
                            return Err("`key` is one key name, such as V, F13 or Space".into());
                        }
                        talk.key = if key.chars().count() == 1 {
                            key.to_uppercase()
                        } else {
                            key.to_owned()
                        };
                    }
                    if let Some(ms) = args.get("release_ms") {
                        let ms = ms
                            .as_u64()
                            .filter(|ms| *ms <= 1000)
                            .ok_or("`release_ms` is a whole number from 0 to 1000")?;
                        talk.release_ms = ms as u32;
                    }
                    let key = if talk.key.is_empty() {
                        "no key yet: set one in its sound settings".to_owned()
                    } else {
                        format!("key {}", talk.key)
                    };
                    format!(
                        "“{}” uses push to {} ({key}, {} ms release)",
                        s.name,
                        if mode == TalkMode::Talk {
                            "talk"
                        } else {
                            "mute"
                        },
                        talk.release_ms
                    )
                }
            };
            engine
                .execute(Command::UpdateSourceAudio {
                    source: s.id,
                    audio,
                })
                .map_err(|e| e.to_string())?;
            ok(message)
        }
        "save_replay" => {
            if !studio.output_status(Output::ReplayBuffer).active {
                return Err(
                    "The replay buffer isn't running, so there's nothing to clip. \
                            The user can start it with the circular-arrow button in Clutch."
                        .into(),
                );
            }
            studio.save_replay()?;
            ok("Saving the clip; it shows in Clips when it's written")
        }
        "add_marker" => {
            studio.add_marker()?;
            ok("Marked this moment in the recording")
        }
        "list_sounds" => Ok(json!({ "pads": studio.pad_names() })),
        "play_sound" => {
            let pad = arg_str(args, "pad")?;
            let pads = studio.pad_names();
            let Some(name) = pads.iter().find(|p| p.eq_ignore_ascii_case(pad)) else {
                return Err(if pads.is_empty() {
                    "There are no reactions yet.".into()
                } else {
                    format!(
                        "There's no reaction named “{pad}”. Pads: {}.",
                        names(pads.iter().map(String::as_str))
                    )
                });
            };
            studio.play_pad(name)?;
            ok(format!("Playing “{name}”"))
        }
        "stop_sounds" => {
            studio.stop_pads();
            ok("Stopped all reactions")
        }
        "start_recording" => set_output(studio, Output::Record, true, "Recording"),
        "stop_recording" if !allow_outputs => Err(ALLOW_OUTPUTS_HINT.into()),
        "stop_recording" => set_output(studio, Output::Record, false, "Recording"),
        "start_streaming" | "stop_streaming" if !allow_outputs => Err(ALLOW_OUTPUTS_HINT.into()),
        "start_streaming" => {
            let mut v = set_output(studio, Output::Stream, true, "The stream")?;
            if !studio.output_status(Output::Stream).active
                && let Some(note) = studio.going_live()
            {
                v["message"] = json!(note);
            }
            let outputs = outputs_json(studio);
            if !outputs.is_empty() {
                v["outputs"] = json!(outputs);
                v["note"] = json!(
                    "Destinations connect over a few seconds; get_live_outputs has what each \
                     platform reports once they're live."
                );
            }
            Ok(v)
        }
        "list_outputs" => Ok(json!({ "outputs": outputs_json(studio) })),
        "get_live_numbers" => studio.live_numbers(),
        "read_chat" => {
            let limit = limit_arg(args, 50, 200);
            let platform = opt_str(args, "platform").map(str::to_lowercase);
            if let Some(p) = &platform
                && !["youtube", "twitch", "kick", "rumble"].contains(&p.as_str())
            {
                return Err(format!(
                    "“{p}” isn't a platform with chat here: youtube, twitch, kick or rumble"
                ));
            }
            studio.read_chat(limit, opt_str(args, "since"), platform.as_deref())
        }
        "list_recordings" => studio.recordings(limit_arg(args, 20, 100)),
        "reload_browser_sources" => crate::variables::reload_all(studio),
        "list_settings_backups" => studio.settings_backups(),
        "backup_settings" => studio.backup_settings(arg_str(args, "name")?),
        "restore_settings" if !allow_outputs => Err(ALLOW_OUTPUTS_HINT.into()),
        "restore_settings" => studio.restore_settings(arg_str(args, "name")?),
        "set_output" => {
            let enabled = args.get("enabled").and_then(Value::as_bool);
            let canvas = opt_str(args, "canvas");
            if enabled.is_none() && canvas.is_none() {
                return Err(
                    "Give `enabled` (true or false), `canvas` (a canvas name), or both".into(),
                );
            }
            let name = find_output(studio, arg_str(args, "name")?)?;
            studio.set_output(&name, enabled, canvas).and_then(ok)
        }
        "start_output" | "stop_output" | "restart_output" if !allow_outputs => {
            Err(ALLOW_OUTPUTS_HINT.into())
        }
        "start_output" | "stop_output" | "restart_output" => {
            let action = match name {
                "start_output" => OutputAction::Start,
                "stop_output" => OutputAction::Stop,
                _ => OutputAction::Restart,
            };
            let output = find_output(studio, arg_str(args, "name")?)?;
            studio.output_action(&output, action).and_then(ok)
        }
        "stop_streaming" => set_output(studio, Output::Stream, false, "The stream"),
        "list_variables" => Ok(crate::variables::list(
            &engine(studio)?.snapshot(),
            &studio.channel_variables(),
        )),
        "set_variable" => crate::variables::set(
            studio,
            arg_str(args, "name")?,
            args.get("value").unwrap_or(&Value::Null),
        )
        .and_then(ok),
        "create_variable" => {
            let options: Vec<String> = args
                .get("options")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            crate::variables::create(
                studio,
                arg_str(args, "name")?,
                arg_str(args, "type")?,
                args.get("value"),
                &options,
                args.get("shared").and_then(Value::as_bool).unwrap_or(false),
            )
            .and_then(ok)
        }
        "start_countdown" => {
            let minutes = args.get("minutes").and_then(Value::as_f64);
            crate::variables::start(
                studio,
                arg_str(args, "name")?,
                minutes,
                opt_str(args, "until"),
            )
            .and_then(ok)
        }
        "stop_countdown" => crate::variables::stop(studio, arg_str(args, "name")?).and_then(ok),
        "reload_browser_source" => {
            crate::variables::reload(studio, arg_str(args, "source")?).and_then(ok)
        }
        "list_templates" => {
            let list: Vec<Value> = studio
                .templates()
                .into_iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "scenes": t.scenes,
                        "variables": t.variables.iter().map(|(name, kind, label)| json!({
                            "name": name, "type": kind, "label": label,
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(json!({ "templates": list }))
        }
        "apply_template" => {
            let values = match args.get("values") {
                None | Some(Value::Null) => serde_json::Map::new(),
                Some(Value::Object(o)) => o.clone(),
                Some(_) => return Err("`values` must be an object of variable values".into()),
            };
            let target = match opt_str(args, "new_setup") {
                Some(name) => {
                    let layout = opt_str(args, "layout").unwrap_or("horizontal");
                    let layout = match layout {
                        "horizontal" => crate::TemplateLayout::Horizontal,
                        "vertical" => crate::TemplateLayout::Vertical,
                        "both" => crate::TemplateLayout::Both,
                        "ultrawide" => crate::TemplateLayout::Wide,
                        other => {
                            return Err(format!(
                                "“{other}” isn't a layout: horizontal, vertical, both or ultrawide"
                            ));
                        }
                    };
                    crate::TemplateTarget::NewSetup {
                        name: name.to_owned(),
                        layout,
                    }
                }
                None => crate::TemplateTarget::Canvases(
                    args.get("canvases")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                ),
            };
            let camera = match args.get("camera") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`camera` must be true or false".into()),
            };
            studio
                .apply_template(arg_str(args, "template")?, target, &values, camera)
                .and_then(ok)
        }
        "list_macros" => Ok(crate::automation::list(&engine(studio)?.snapshot())),
        "get_macro" => crate::automation::get(&engine(studio)?.snapshot(), arg_str(args, "name")?),
        "save_macro" => crate::automation::save(
            studio,
            args.get("macro").ok_or("`macro` (an object) is required")?,
        )
        .and_then(ok),
        "delete_macro" => crate::automation::delete(studio, arg_str(args, "name")?).and_then(ok),
        "run_macro" => {
            let name = arg_str(args, "name")?;
            let p = engine(studio)?.snapshot();
            let found = p
                .automation
                .macros
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name.trim()))
                .map(|m| m.name.clone())
                .ok_or_else(|| {
                    format!(
                        "There's no macro named “{name}”. Macros: {}.",
                        names(p.automation.macros.iter().map(|m| m.name.as_str()))
                    )
                })?;
            studio.run_macro(&found)?;
            ok(format!("Ran “{found}”"))
        }
        "get_transition" => Ok(crate::automation::transition(&engine(studio)?.snapshot())),
        "set_transition" => crate::automation::set_transition(studio, args).and_then(ok),
        other => Err(format!("Clutch has no tool named “{other}”")),
    }
}
