# Design: Stream templates

## What a template is
A folder shipped with Clutch:
```
templates/<id>/template.json      name, description, previews, variables, scenes, transition
templates/<id>/shared/            fonts, css, js, built-in background images
templates/<id>/<h|v>/<scene>/index.html + clutch.json
```
- `template.json` lists the variables the template uses (name, type, default), the four
  scenes and, per orientation, each scene's items: the page, and spots for `game`, `camera`,
  `chat` and `alerts` as rectangles at 1920x1080 or 1080x1920, with masks and show/hide
  animations. Spots scale with the canvas like other layouts.
- Each page's `clutch.json` lists its fields; every field is bound to a variable when the
  template is added. Pages never hold text of their own beyond labels like "Starting soon",
  which are fields too (so they can be translated or reworded).
- Fonts are open-licensed and shipped; nothing loads from the internet.
- Pages use `/clutch.js` only: no frameworks or build step, so an editable copy is plain HTML.

## Dynamic values
Variables, not page settings, carry the content, because variables are shared by every canvas
of a setup, can be changed by macros, hotkeys (Next option), the API and MCP, and fire
"Variable changes" triggers. A template that finds a variable of the same name and type
already in the setup uses it instead of making a new one, so two templates (or a template on
both canvases) share `channel`, `topic` and `game`.

Fallbacks: a text field bound to `topic` shows the stream title when `topic` is empty; `game`
shows the Go Live category. This is a page-side rule (`clutch.js` passes the built-in
`title` and `category` alongside), so the variables stay plain.

## Moves
Matching works by source in list order (transitions spec). A template therefore uses one
camera source, one game source, one chat source and one name-plate page across its scenes,
in the same list order, and sets "Move matching items" on the scene transition with the
template's ease (Neon: Spring, Clean: Smooth, Frost: Smooth with a curved path). Masks per
scene give the shape morphs.

## Building scenes
`templates::add(project, canvases, template, options, values)`:
1. Creates missing variables.
2. Creates one browser source per page (a `template:` folder reference resolved at load, so a
   Clutch update updates the pages), with fields bound to the variables.
3. Builds the four scenes, placing the user's sources (or none) in the spots.
4. Sets the setup's transition (one for every canvas) and the item animations.
5. Optionally adds the starter macros, switched off.
All in one command batch, so adding a template is one undo step. "Both" runs it for each
canvas and links the vertical canvas's scene switching to the main one.

## MCP
New tools call the same code as the UI through the command bus. `save_macro` takes the macro
JSON of the setup file, so agents and people describe macros the same way; unknown step types
are refused (not stored), with the error naming the step. Tools that change the setup are
allowed by the same MCP setting as the other changing tools.

## Quality bar
- Each page checked at 1920x1080 and 1080x1920 with long names, long game titles, empty
  variables and no camera (nothing overflows or overlaps the chat spot).
- Live page: under 2% extra GPU at 1080p60 on the reference machine.
- Original work only: no layouts, artwork or wording taken from existing overlay packs.

## Alternatives considered
- Native text and shape sources only: no countdown animation or ticker; a much weaker look.
- Downloading templates on demand: smaller app, but first run must work offline.
