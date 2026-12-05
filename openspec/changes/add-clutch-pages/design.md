# Design: Pages that Clutch drives

## Serving a page folder
- A browser source gets `folder: Option<String>`. When set, its URL is built by the app as
  `http://127.0.0.1:<port>/p/<token>/<source-id>/index.html`, the same way `page_source_type`
  builds the Alerts URL today.
- The token sits **in the path**, not the query, so relative links inside the page
  (`dx.css`, `assets/logo.png`) resolve and still carry it.
- The server maps `<source-id>` to the registered folder and serves only files inside it. The
  path is normalised; `..`, absolute paths and links that resolve outside the folder are
  rejected with 404. Range requests reuse `serve_file`.
- The page's WebSocket stays `/ws?t=<token>&source=<id>`; `/clutch.js` reads the token and
  source from its own URL, so pages never handle them.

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
- Parsed into the existing `PropertySchema`, so the Inspector code that shows Alerts settings
  shows these fields. Unknown types are shown as text and logged; a broken `clutch.json` shows
  one error line in the Inspector and the page still loads.
- Field values are saved in the source settings under `fields`. `image` values are registered
  with the asset route and sent as URLs.
- The folder is watched; an edited `clutch.json` updates the Inspector without a restart.

## Shared stream info
- `Project.info: BTreeMap<String, InfoValue>`, `#[serde(default)]`. `InfoValue` is
  `Text(String) | Number(f64) | Countdown { ends_at_ms: Option<i64>, paused_left_ms: Option<i64> }`.
- A field with `"info": "<key>"` reads and writes `Project.info[key]` instead of its own
  setting. The Inspector marks it "Shared with the setup" and shows which pages use it.
- Edits go through the command bus (`SetInfo`, `StartCountdown`, `StopCountdown`), so they undo
  and reach the API, macros and every page the same way.
- Defaults: a new setup has `game` filled from the setup's saved stream details category when
  there is one.
- Countdown numbers come from `ends_at_ms` and each page's clock. Pages compute the display
  locally each frame; Clutch only sends the end time when it changes.

## Messages to pages
Sent as JSON on the page's WebSocket. Every message is small and only sent on change, except
`audio`.

| type | when | body |
|---|---|---|
| `fields` | connect, on change | the page's field values, shared ones resolved |
| `info` | connect, on change | all shared values of the setup |
| `air` | connect, on change | `{ on: bool, canvas, width, height }` |
| `outputs` | connect, on change | `{ streaming, recording, started_at_ms }` |
| `transition` | on a scene change | `{ to_scene, kind, duration_ms, point_ms }` |
| `audio` | ~30 Hz, only if asked | `{ level, peak, bands: [..] }` |

`config` stays as an alias of `fields` for the built-in pages.

## On-air state and frame rate
- The engine already knows which scenes are on air per canvas. An item is on air when its scene
  is on air on its canvas (or nested in one that is). The app turns changes into `air`
  messages for page sources.
- "Slow down when off air": the browser host gets `set_rate(id, fps)`; the helper switches the
  page's frame rate. Off air means 1 fps, not hidden, so timers keep running and the first frame
  on air is current. "Reload when shown" calls the existing `reload(id)` on the off-to-on edge.

## Audio for pages
- The audio thread must not do analysis. When at least one page asks for a source, the mixer
  copies that source's post-fader block into a lock-free ring (preallocated, dropped if full).
- A worker thread reads the ring, runs a 1024-point FFT at about 30 Hz, groups it into log
  bands, and sends `audio` to the pages that asked. No page asking means no copy.

## Placeholders in text sources
`{key}` is replaced by the shared value; `{countdown:key}` by `mm:ss`; `{uptime}` by the stream
time (or empty offline); `{time}` by the clock. A text source with a placeholder redraws once a
second; others don't change. `{{` writes a literal brace.

## Alternatives considered
- **Polling a file** (what pages do today): no Inspector, no shared state, no on-air signal.
- **A separate page source kind:** more code paths; a folder option on the browser source keeps
  CSS, size, interaction and crash isolation as they are.
