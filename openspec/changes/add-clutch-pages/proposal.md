# Change: Pages that Clutch drives (fields, shared info, live state)

## Why
Streamers build their Starting Soon, Be Right Back and Ending scenes as HTML pages in browser
sources. The text on those pages changes every stream: tonight's game, the countdown, the next
stream's time, rotating tips. Today that text lives inside the page files, so:
- The user opens a text editor mid-stream to change "Tonight: PUBG" or restart the countdown.
  Nothing in Clutch can edit it.
- A setup with a horizontal and a vertical canvas has two pages per scene. Each has its own copy
  of the text and its own countdown, and they drift apart.
- A page can't tell when its scene goes on air, so it can't restart its intro or reset a timer.
  Off-air pages keep rendering at full frame rate.
- Pages opened as local files can't analyse their own music (Chromium treats `file://` media
  as cross-origin), so a visualizer has to fake the audio. `fetch()` of local files fails too.
- A page can be reloaded from the Inspector only, not from the remote API, MCP or a macro.

Clutch already serves its own pages (Alerts, Chat overlay, soundboard effects) from the local
overlay server and turns their settings into Inspector fields. This change opens that path to
the user's own pages.

## What Changes
- **Pages served by Clutch.** A browser source showing a local HTML file can have Clutch serve
  it, with the files in its folder, from the overlay server over `http://127.0.0.1` ("Serve
  through Clutch", on by itself when the folder has a `clutch.json`). Web Audio and `fetch()`
  then work as on any website. Other pages keep working unchanged.
- **Fields defined by the page.** A `clutch.json` in the folder lists the page's fields (text,
  number, on/off, color, image, choice, list, date and time, countdown). The Inspector shows
  them like the Alerts settings. Changes reach the page at once, without a reload.
- **Stream info shared by the setup.** A field can be tied to a shared value of the setup
  ("game", "next stream", "handle", a countdown). Every page and canvas that uses it shows the
  same value; one edit updates the horizontal and the vertical page together. The setup's shared
  values are listed and edited in one place, a **Stream info** section in the live panel.
- **Countdowns.** A countdown is stored as an end time, so every page shows the same number.
  It can be started for N minutes or to a clock time from Stream info, a macro, a hotkey, the
  remote API or MCP. A new trigger, **Countdown finished**, can switch to the Live scene.
- **Text sources use shared values too:** `{game}`, `{next_stream}`, `{countdown:start}`,
  `{uptime}` and `{time}` in a text source are replaced live.
- **Live state for pages,** pushed over the page's existing WebSocket: whether its scene is on
  air (and on which canvas, at what size), stream and recording state with start time (for
  uptime), scene transitions with their switch point, and, when the page asks for it, the audio
  level and a coarse spectrum of a named source or a canvas mix.
- **A small script for pages,** `/clutch.js`, so a page needs no protocol code:
  `Clutch.on("fields" | "info" | "air" | "outputs" | "transition" | "audio", fn)`.
- **Browser source options:** "Slow down when off air" (on by default for page folders; the
  page drops to 1 fps and is told so) and "Reload when shown". **Reload** becomes a command the
  remote API, MCP and macros can call.

## Out of scope
- Pages editing shared values back (pages read; Clutch writes). Can follow later.
- A visual page editor. Pages are written by hand or come from stream kits
  (`add-stream-kits`).

## Impact
- Affected specs: browser-source, automation, remote-api, video-sources.
- Affected code:
  - `apps/estream/src/overlay/mod.rs`: `/p/<token>/<source>/...` folder route, `/clutch.js`,
    state messages; `overlay/live.rs` (on air) and `overlay/audio.rs` (sound analysis).
  - New `crates/estream-capture/src/media/page_fields.rs`: `clutch.json` to Inspector settings
    and field values; `text_vars.rs`: text placeholders.
  - `crates/estream-capture/src/media/browser.rs`: "Serve through Clutch", off-air frame rate
    cap, reload on show.
  - `crates/estream-project`: `Project.info` (shared values) with serde defaults.
  - `crates/estream-engine`: the `SetInfo` command (countdowns are info values with an end
    time, so starting and stopping one is `SetInfo` too).
  - Sound analysis: a mixer sink copies into a lock-free ring; a worker thread analyses it
    (nothing on the audio thread beyond the copy).
  - `crates/estream-automation`: Start countdown step, Countdown finished trigger.
  - `crates/estream-api`: requests and MCP tools for info, countdowns and reload.
  - `crates/estream-capture/src/media/text.rs`: placeholder substitution.
  - UI: Inspector fields for page sources, Stream info section in the live panel.
- Old setups load unchanged: new fields default to off/empty.
