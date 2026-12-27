# Change: Wide canvas sizes, and stream templates laid out for them

## Why
Canvas sizes on offer are 16:9 or vertical. An ultrawide canvas has to be typed in as a custom
size, and only in Canvas settings of a canvas that exists already.

The stream templates don't fit such a canvas either. They have a 16:9 and a 9:16 layout; on
3440 × 1440 the camera, chat and name plate spots are stretched to the full width, while the pages
stay 16:9 in the middle. The camera then sits beside the frame drawn for it, and the background
leaves the sides empty.

## What Changes
- **Wide canvas sizes**, wherever sizes are offered (first run, adding a canvas, Canvas settings):
  - 2560 × 1080 at 60 fps (21:9)
  - 3440 × 1440 at 60 fps (21:9)
  - 3840 × 1600 at 60 fps (24:10)
  - 3840 × 1080 at 60 fps (32:9)

  A new wide canvas is named "Ultrawide". In Canvas settings the list says which sizes are wide, as
  it does for vertical ones.
- **A wide layout for every template** (Arena, Clean, Frost and Neon) and each of its four scenes,
  with and without a camera. Backgrounds and tickers reach both edges. In Live the game fills the
  canvas, with the camera, chat and name plate near the sides. In the other scenes the text, camera
  and chat use the extra width instead of being stretched.
- **Picked by itself.** Adding a template to a canvas wider than 2:1 uses the wide layout. It is
  made for 21:9; on a wider canvas the spots keep their shape and the background fills the rest.
- **New setup from a template:** "Ultrawide 21:9" beside Horizontal, Vertical and Both. It makes a
  2560 × 1080 canvas.
- **Remote control:** `apply_template` accepts the wide shape for a new setup.

Setups that already use a template keep their scenes as they are. Adding the template again gives the
wide version.

## Out of scope
- New template looks. This adds a layout to the four there are.
- Canvases wider than 4096 pixels, such as 5120 × 1440: that is Clutch's limit for a canvas.
- Montages and shorts in 21:9.
- Changing how a destination crops or adds bars to a wide picture.

## Impact
- Affected specs: `multi-canvas`; `stream-templates` (new)
- Affected code: `apps/estream/src/presets.rs`, `src/templates.rs`, `src/app.rs`,
  `ui/overlays.slint`, the MCP tool, and `apps/estream/templates/*` (`template.json`, `theme.css`,
  `shared/template.js`, `shared/base.css`)
