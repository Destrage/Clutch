# Change: Stream kits (ready-made scene sets, horizontal and vertical)

## Why
A good-looking stream needs Starting Soon, Live, Be Right Back and Ending scenes that match.
Building them takes a designer's afternoon: HTML pages, a countdown, a ticker, a frame for the
game and camera, then the same again for a vertical canvas. Clutch's first run makes plain
"Starting soon" and "Be right back" scenes with centred text on a solid color. Most users
won't go further.

With `add-clutch-pages`, scene pages can be edited from Clutch and share stream info across
canvases. Stream kits use that to give every user a finished, editable look in a few clicks.

## What Changes
- **Three kits**, each an original design shipped with Clutch, each in a **horizontal (16:9)**
  and a **vertical (9:16)** version that is laid out for the format, not cropped:
  - **Neon:** dark, glowing accent color, moving gradient, large countdown, audio bars that
    follow the music.
  - **Clean:** light and flat, large type, soft color blocks, calm motion.
  - **Frost:** frosted glass panels over a slowly drifting, blurred background (the user's own
    image, or a built-in one).
- **Four scenes per kit:** Starting Soon (countdown, tonight's game, rotating lines, chat), Live
  (frame and name plate around the game capture, camera spot, chat and alerts spots), Be Right
  Back (timer, rotating lines, chat), Ending (thanks, next stream, socials).
- **Made yours from Clutch:** each kit page uses page fields, so name, logo, accent color,
  game, next stream, socials, ticker lines, optional music and countdowns are edited in the
  Inspector or the Stream info section. Shared values (game, countdowns, next stream) are the
  setup's, so horizontal and vertical stay in step.
- **Where kits are offered:**
  - First run: a "Stream kit" step with the three looks and a preview of each.
  - New setup: "From a stream kit", choosing Horizontal, Vertical or Both. Both makes two
    canvases whose scenes switch together.
  - An open setup: "Add stream kit scenes" to a chosen canvas; the user's own capture, camera,
    chat and alerts sources are placed into the Live scene's spots.
- **Matching transition:** each kit sets a built-in transition that suits it (no video file).
- **Editable copy:** "Customize the page files" copies a kit's pages to a folder of the user's
  choosing and points the sources there, for people who want to change the HTML.
- **Light on the machine:** kit pages slow down while off air, and the Live scene's page only
  animates on changes (name plate, alerts spot), not every frame.

## Out of scope
- Kit stingers (video transitions). A vertical-aware stinger needs the per-canvas stinger
  layout change first; kits can add stingers after that.
- **A Templates tab** (next to Clips and Chat) where people make, edit and manage their own
  templates and kits. Planned as a follow-up change once kits ship.
- A kit store or downloading kits made by others.
- Music: kits ship without music. The user can pick a file of their own.

## Impact
- Affected specs: new `stream-kits`; onboarding (first-run step).
- Depends on: `add-clutch-pages` (page folders, fields, shared info, live state).
- Affected code:
  - New `apps/estream/kits/<kit>/<orientation>/<scene>/` page folders with `clutch.json`,
    shipped with the app (Windows, macOS and Linux packages).
  - Overlay server: read-only `/kit/...` route for shipped pages.
  - `apps/estream/src/presets.rs`: build kit scenes for a canvas, place existing sources.
  - First-run, New setup and setup menus in the UI.
