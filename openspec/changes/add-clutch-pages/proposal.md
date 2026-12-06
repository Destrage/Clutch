# Change: Stream variables, and pages that Clutch drives

## Why
Scene graphics change every stream: tonight's game, a countdown, the next stream's time, the
ticker lines, a logo. Today those values sit inside each source: in a page's files, in a text
source's text, in an image source's file. So:
- Changing "Tonight: PUBG" means opening a text editor mid-stream, or finding every source that
  shows it.
- A setup with a horizontal and a vertical canvas has two copies of everything, and they drift
  apart.
- A page can't tell when its scene goes on air, can't analyse its own music (Chromium treats
  `file://` media as cross-origin) and can't be reloaded from the API, MCP or a macro.

Clutch should keep these values in one place, as **stream variables**, and let any source take a
setting from a variable. A page template then only says what it needs ("a title, a logo, a
countdown"), and each setup decides which variables feed it.

## What Changes
- **Stream variables.** A setup has its own list of typed variables:
  - Types: text, number, on/off, color, file (image, video, sound or any), choice (a list of
    options), list (lines), countdown.
  - **Shared variables** (a switch on each one) are the same in every setup and are kept in a
    shared file, like shared macros: a handle, socials, a logo.
  - Built-in read-only values: `uptime`, `time`, and the setup's saved `title` and `category`.
- **A Variables panel,** a studio dock like the Soundboard, lists every variable with an editor
  for its type (text field, number, switch, color, file picker, choice list, lines, countdown).
  - Edits wait until **Apply**, then every bound source changes at once, as one undo step.
    **Revert** drops them.
  - Countdowns start (minutes, or a clock time to count to) and stop at once.
  - Add, rename, retype, reorder, share and remove variables there.
- **Any source setting can be bound to a variable.** In the Inspector every setting gets a link
  button: pick a variable of a fitting type, or **Make a variable from this** (creates it with
  the current value and binds it). A bound setting shows the variable's name and value. Text,
  image, media, color and browser sources work this way, and future sources do too, since
  binding is resolved before a source sees its settings.
- **Pages served by Clutch.** A browser source with a local HTML file can have Clutch serve it
  and its folder over `http://127.0.0.1` ("Serve through Clutch", on by itself when the folder
  has a `clutch.json`), so Web Audio and `fetch()` work as on any website.
- **Page inputs.** A page's `clutch.json` lists its inputs and their types. They show as normal
  settings of the browser source, so each can have a fixed value or be bound to a variable. An
  input can suggest a variable name; **Connect to variables** binds every input to the variable
  of that name, creating the missing ones. A page template is reusable in any setup.
- **Live state for pages,** over the page's WebSocket: its inputs, all variables, whether it is
  on air (canvas and size), stream and recording state, scene transitions with their switch
  point, and, when `clutch.json` asks, sound level and a coarse spectrum. A script,
  `/clutch.js`, gives pages `Clutch.on(...)`.
- **Pages can set variables** when their source allows it ("Page can change variables", off by
  default): `Clutch.set("score", 3)`. Interactive pages and future sources can feed variables
  this way.
- **Browser source options:** "Slow down when off air" (on by default for served pages) and
  "Reload when shown"; **Reload** as a command.
- **Text placeholders:** `{game}`, `{countdown:start}`, `{uptime}`, `{time}` in text sources,
  for text that mixes several values.
- **Automation and remote control:** macro steps Set variable, Start countdown, Stop countdown,
  Reload page; triggers Countdown ends and Variable changes; vendor requests and MCP tools to
  list, create and set variables, start and stop countdowns and reload pages.

## Out of scope
- A visual page editor. Pages are written by hand or come from stream kits
  (`add-stream-kits`).
- Variables computed from others (expressions).

## Impact
- Affected specs: new `variables`; browser-source, automation, remote-api, video-sources.
- Affected code:
  - `crates/estream-project`: `Project.variables`, `SourceDef.bindings`, shared variables file.
  - `crates/estream-engine`: variable commands; binding resolved before a source gets its
    settings; sources re-updated when a variable they use changes.
  - `crates/estream-capture`: page inputs (`page_fields.rs`), browser source options,
    placeholders (`text_vars.rs`).
  - `apps/estream`: Variables dock, Inspector link buttons, overlay server routes and messages
    (`overlay/`), sound analysis.
  - `crates/estream-automation`, `crates/estream-api`: steps, triggers, requests, MCP tools.
- Old setups load unchanged: no variables, no bindings, every new option off.
