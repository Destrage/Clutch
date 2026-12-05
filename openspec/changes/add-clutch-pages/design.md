# Design: Pages that Clutch drives

## Serving a local page
- A browser source with a local file gets `serve` ("Serve through Clutch"). It is on by itself
  when a `clutch.json` sits next to the page. The capture crate asks the app for the address
  through a hook (`browser::set_server`), and the app answers
  `http://127.0.0.1:<port>/p/<token>/<source-id>/<file name>`.
- The token sits **in the path**, not the query, so relative links inside the page
  (`dx.css`, `assets/logo.png`) resolve and still carry it.
- The server maps `<source-id>` to the page file and serves only files inside its folder. The
  path is percent-decoded; `..`, absolute paths, backslashes and links that resolve outside
  the folder are rejected with 404. Range requests reuse `serve_file`.
- The page's WebSocket stays `/ws?t=<token>&source=<id>`; `/clutch.js` (served without a
  token: it holds nothing private) reads the token and source from its own URL, so pages never
  handle them.
- A page that used to reach files outside its folder (`../../music.wav`) must move them in, or
  take them as an `image`/`file` field (sent as an `/asset/<id>` address).

## `clutch.json`
```json
{ "name": "Starting Soon",
  "fields": [
    { "id": "game",  "type": "text",      "label": "Game tonight", "default": "Apex", "info": "game" },
    { "id": "start", "type": "countdown", "label": "Starting in",  "info": "start" },
    { "id": "tips",  "type": "list",      "label": "Ticker lines" },
    { "id": "accent","type": "color",     "label": "Accent", "default": "#8ec5ff" } ],
  "audio": { "source": "Music", "bands": 32 } }
```
- Parsed into Inspector settings (`Property`), appended to the browser source's own. Unknown
  types show as text; a broken `clutch.json` puts its error under "Serve through Clutch" and
  the page still loads.
- Field values are saved in the source settings as `field_<id>`. `image` and `file` values are
  registered with the asset route and sent as addresses; colors as CSS; lists as arrays.
- `clutch.json` is read again when its modification time changes, so edits show without a
  restart.
- Fields with `"info"`, and every `countdown` field, are shared: they are not in the Inspector
  but in the live panel's Stream info list, and the page gets the shared value.

## Shared stream info
- `Project.info: BTreeMap<String, InfoValue>`, `#[serde(default)]`. `InfoValue` is
  `Text(String) | Number(f64) | Countdown { ends_at_ms: Option<i64>, paused_left_ms: Option<i64> }`.
- A field with `"info": "<key>"` reads and writes `Project.info[key]` instead of its own
  setting. The Inspector marks it "Shared with the setup" and shows which pages use it.
- Edits go through the command bus (`SetInfo`; starting a countdown stores its end time, stopping
  it stores a stopped countdown), so they undo and reach the API, macros and every page the
  same way. Typing in a value merges into one undo step per value.
- `game` shows the open setup's saved Kick or Twitch category until the user sets it (not
  stored, so it follows the saved details).
- Countdown numbers come from `ends_at_ms` and each page's clock. Pages compute the display
  locally each frame; Clutch only sends the end time when it changes.

## Messages to pages
Sent as JSON on the page's WebSocket. Every message is small and only sent on change, except
`audio`.

| type | when | body |
|---|---|---|
| `config` | connect, on change | the page's field values, shared ones resolved (`Clutch.on("fields")`) |
| `info` | connect, on change | all shared values of the setup |
| `air` | connect, on change | `{ on, canvas, width, height, canvases }` (first canvas showing it) |
| `outputs` | connect, on change | `{ streaming, started_at_ms, recording, recording_started_at_ms }` |
| `transition` | on a scene change | `{ to_scene, kind, duration_ms, point_ms }` |
| `audio` | ~30 Hz, only if asked | `{ level, peak, bands: [..] }` |

On the wire the field values keep the built-in pages' `config` type; `/clutch.js` hands them
to `Clutch.on("fields")`. Built-in pages ignore the new message types.

## On-air state and frame rate
- A page is on air on a canvas when that canvas's on-air scene shows it (a visible item, inside
  groups too). The app checks this on every overlay sync (4 times a second) and at once when a
  scene changes, and sends `air` when it changes.
- "Slow down when off air": the browser host gets `set_rate_cap(id, Some(1))`; the helper
  already changes a page's frame rate live. Off air means 1 fps, not hidden, so timers and audio
  keep running. The cap waits for the transition plus half a second, so an outgoing scene keeps
  its frame rate during the transition, and is lifted at once when the page is on air or in
  the studio-mode Preview. "Reload when shown" calls `reload(id)` on the off-to-on edge.

## Audio for pages
- A page asks in `clutch.json`: `"audio": { "source": "Music", "bands": 32 }` (or `"canvas":
  "Main"` for a canvas mix). While such a page is connected, the app adds a mixer sink
  (`TrackSink`, as recordings use) that copies the source's post-fader block, or track 1 of the
  canvas mix, into a preallocated lock-free ring, whole blocks only, dropped when full.
- A worker thread reads the ring, runs a Hann-windowed 1024-point FFT about 30 times a second,
  groups it into log bands from 40 Hz to 16 kHz (-70 to -10 dB as 0 to 1), and sends `audio`
  with level and peak. When the page disconnects, the sink closes and the mixer drops it. No
  page asking means no sink at all.

## Placeholders in text sources
`{key}` is replaced by the shared value; `{countdown:key}` by `mm:ss`; `{uptime}` by the stream
time (or empty offline); `{time}` by the clock. A text source with a placeholder redraws once a
second; others don't change. `{{` writes a literal brace.

## Alternatives considered
- **Polling a file** (what pages do today): no Inspector, no shared state, no on-air signal.
- **A separate page source kind:** more code paths; a folder option on the browser source keeps
  CSS, size, interaction and crash isolation as they are.
