# Design: Stream kits

## What a kit is
A folder shipped with Clutch:
```
kits/<kit>/kit.json              name, description, preview images, transition
kits/<kit>/shared/               fonts, css, js, built-in background images
kits/<kit>/<h|v>/<scene>/index.html + clutch.json
```
- `kit.json` lists the four scenes and, per orientation, the spots in the Live scene
  (`game`, `camera`, `chat`, `alerts`) as rectangles in canvas pixels at 1920x1080 or
  1080x1920. Spots scale with the canvas like other layouts (`interact.rs` scaling rule).
- Fonts are open-licensed and shipped in `shared/`; nothing loads from the internet.
- Pages use `/clutch.js` only: no frameworks, no build step, so an editable copy is plain HTML.

## Building scenes
`presets::add_kit(project, canvas, kit, orientation, place: Sources)`:
1. Creates one browser source per scene, pointing at the shipped page (`kit:` folder
   reference, resolved at load to the app's kit folder, so updates to Clutch update the
   pages).
2. Creates shared info keys the kit uses, if missing: `name`, `game`, `next_stream`, `start`
   (countdown), `brb` (countdown), `socials`, `lines`.
3. Live scene: the page item, then the user's game capture, camera, chat overlay and alerts
   items fitted into the spots, above or below the page as the kit says (frame over game,
   name plate over camera).
4. One command batch, so adding a kit undoes in one step.
"Both" calls it for each canvas and sets the vertical canvas to switch scenes with the main one.

## Editable copy
Copies `shared/` and the used orientation's scene folders to the chosen folder, rewrites the
sources to that folder, and keeps field values. The copy no longer updates with Clutch.

## Quality bar
- Every page is checked at 1920x1080 and 1080x1920 with long names, long game titles and empty
  fields (nothing overflows or overlaps the chat spot).
- Live scene page: under 2% extra GPU on the reference machine at 1080p60, measured with the
  existing benchmark.
- Pages look right with the four default spots empty (a first-run user without a camera).
- Original work only: no layouts, artwork or wording taken from existing overlay packs.

## Alternatives considered
- **Native scenes only (text and shape sources):** no animation, countdown or ticker; much
  weaker look.
- **Downloading kits on demand:** smaller app, but first run must work offline.
