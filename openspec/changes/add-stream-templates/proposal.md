# Change: Stream templates (three finished looks, dynamic, horizontal and vertical)

## Why
A good-looking stream needs Starting Soon, Live, Be Right Back and Ending scenes that match
and that know what tonight's stream is about. Clutch's first run makes plain "Starting soon"
and "Be right back" scenes: centred text on a solid color. That's fine for a very basic setup,
but building a good one takes a designer's afternoon, then again for a vertical canvas.

Clutch now has what templates need to be fully dynamic: stream variables shared across
canvases, page fields bound to them, countdowns, macros with If steps, "Move matching items"
with shape morphs, and show and hide animations. Templates use all of it.

This supersedes the earlier `add-stream-kits` draft (never opened), which was written before
stream variables existed.

## What Changes
- **Three templates**, each an original design shipped with Clutch, each in a horizontal
  (16:9) and a vertical (9:16) version laid out for the format, not cropped:
  - **Neon:** dark, glowing accent color, moving gradient, large countdown, audio bars that
    follow the music.
  - **Clean:** light and flat, large type, soft color blocks, calm motion.
  - **Frost:** frosted glass panels over a slowly drifting, blurred background (the user's own
    image or a built-in one).
- **Four scenes each:** Starting Soon (countdown, topic, game, rotating lines, chat), Live
  (frame and name plate around the game, camera spot, chat and alerts spots), Be Right Back
  (timer, rotating lines, camera, chat), Ending (thanks, next stream, socials).
- **Completely dynamic.** Every word, color and image on a template comes from a stream
  variable, never fixed in the page. Adding a template creates the variables it uses, if the
  setup doesn't have them:
  - `channel` (channel name), `topic` (what the stream is about), `game`, `accent` (color),
    `logo` (image), `next_stream`, `socials` (list), `lines` (list, rotated on screen),
    `music` (file, optional), and the `starting` and `brb` countdowns.
  - Stream details fill in by themselves when not set: `topic` falls back to the stream
    title and `game` to the category from Go Live.
  - Change a variable on the Automation page, the studio's Variables dock, a macro, the remote
    API or MCP, and every scene on every canvas follows at once.
- **Moves between scenes.** Each template's scenes reuse the same camera, game, chat and name
  plate items, laid out differently, and turn on "Move matching items" with an ease that
  suits the look. Going from Starting Soon to Live, the camera glides from the centre into its
  corner and its mask morphs (Frost: circle to rounded rectangle). Overlays such as alerts and
  the ticker get show and hide animations.
- **Starter macros (optional, off by default):** "Go live: Starting Soon, then Live when the
  countdown ends", and "Next game" on a hotkey (the Next option step on `game`).
- **Where templates are offered:**
  - First run: a Template step with the three looks (a preview of each) and "No template",
    which keeps today's plain scenes.
  - New setup: "From a template", choosing Horizontal, Vertical or Both. Both makes two
    canvases whose scenes switch together.
  - The open setup: "Add template scenes" to a chosen canvas. The user's own game capture,
    camera, chat and alerts are placed into the Live scene's spots.
- **Editable copy:** "Customize the page files" copies a template's pages to a folder and
  points the sources there, for people who want to change the HTML.
- **Light on the machine:** template pages slow down while off air, and the Live page only
  redraws on changes (name plate, alerts spot), not every frame.
- **AI agents can do all of it over MCP:**
  - `list_templates` and `apply_template` (to a canvas, or a new setup: horizontal, vertical
    or both).
  - Macros: `list_macros`, `get_macro`, `run_macro`, `save_macro` (create or replace one from
    the same JSON the macro file uses, including If and Next option steps) and
    `delete_macro`.
  - Transitions: `get_transition` and `set_transition` (kind, duration, Move matching items,
    ease).
  - Variables are already in MCP (list, set, create, countdowns), so an agent can set up a
    template and fill in the channel, topic and game in one go.

## Not in this change
- A page where people share their setups and templates. Planned later, and this change keeps
  templates in a folder format that could be shared.
- A Templates tab for making and managing your own templates (after this ships).
- Stingers (video transitions) in templates: a vertical-aware stinger needs the per-canvas
  stinger change first.
- Music: templates ship without music; the user can pick a file.

## Impact
- New spec: stream-templates. Changed specs: onboarding (first-run step), remote-api (MCP
  tools).
- Affected code:
  - New `apps/estream/templates/<template>/` folders (pages, fonts, images, `template.json`),
    shipped in the Windows, macOS and Linux packages.
  - Overlay server: read-only route for the shipped template pages.
  - `apps/estream/src/presets.rs`: build template scenes for a canvas, create variables,
    place existing sources, set transitions and animations; one undo step.
  - First run, New setup and the scene menu in the UI.
  - `estream-api`: the new MCP tools and matching remote API requests.
- Depends on add-clutch-pages (variables, page fields) and add-macro-conditions /
  add-variable-cycle (starter macros).
