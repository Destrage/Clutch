# Change: Soundboard with optional on-stream effects

## Why
Streamers want to fire meme sounds and quick effects (an air horn, a "bruh", a confetti burst,
a reaction GIF) with one click while live. Today that needs a separate soundboard app routed
into Clutch as an audio source, plus a browser source for visuals. Clutch already plays
sounds and animations for stream alerts, so it can offer this directly on the Live deck.

## What Changes
- **Soundboard** panel on the Live deck (once the board has a page) and in the studio as a
  panel opened from the top bar's soundboard button or the command palette: a grid of pads.
  Each pad has a **name**, an **icon** (an emoji or short text, or the visual's picture when
  it is an image), a **colour**, and plays when clicked.
- **Each pad has:**
  - **Sound** (WAV, OGG, MP3, FLAC, Opus, M4A), its own volume, and optional trim
    (start/end).
  - **Who hears it:** stream and me (default), stream only, or me only.
  - **Visual (optional):** a picture, GIF, animated WebP/APNG or video (WebM with alpha
    recommended, or MP4), shown on the canvas at one of nine places (corners, edges, centre),
    at a size (share of the canvas width), for a time (0: a video's own length; pictures 3 s),
    with an enter/exit animation (none, fade, pop, slide). It can be shown with or without the
    sound.
  - **Canvases:** which canvases show the visual (all by default).
  - **When pressed again while playing:** restart, stop, or play over (layer).
  - **Hotkey (optional)**, through the existing global hotkeys.
- **Editing:** "Edit soundboard" on the panel (or the command palette) opens the soundboard
  editor. Add a pad with +, with **Add files…** (one pad per file), or by dropping sound,
  picture or video files on the Clutch window while the soundboard is open. Move pads earlier
  or later, or to another page. Pads are grouped into pages (tabs) such as "Memes" and
  "Hype". Every edit is one undo step.
- **Audio path:** the soundboard is one audio source in the mixer, called "Soundboard", with its
  own knob, mute and track routing, so it can be kept off a recording track or the VOD track.
  It is added on first use and mixed in every scene. What the streamer hears ("me only" pads,
  and the monitoring half of "stream and me") plays on the monitoring device, so the
  Soundboard source's own monitoring stays off.
- **Visual path:** a "Soundboard effects" layer (one per canvas, sized to it) is added on first
  use at the top of each of the canvas's scenes, and moved back to the top when something is
  added above it, so effects show over everything in every scene. It is a page of Clutch's
  overlay server (like Alerts), drawn by the browser source with alpha video and animations.
  Pad sounds never play in the page.
- **Stop all** button and a global hotkey stop every sound and visual at once.
- **Automation and remote control:** "Play pad" and "Stop sounds" are macro steps. Over the
  obs-websocket protocol, pads are listed as hotkeys ("Soundboard: Air horn", plus
  "Soundboard: Stop all") for Stream Deck hotkey buttons, and `CallVendorRequest` with vendor
  `clutch` answers `PlaySoundboardPad` (`pad`), `StopSoundboard` and `GetSoundboardPadList`.
  An MCP tool follows once `add-mcp-server` is on main.
- **Sharing:** a soundboard can be exported and imported as one `.clutchsound` file (a zip with
  `board.json` and the media). Hotkeys and canvas choices stay with the sharer; imported media
  is unpacked into its own folder. Pads are saved with the setup, so each game setup can have
  its own board.
- No sounds or effects ship as presets in this change. A small built-in pack can follow once
  it has licensed (CC0) media.

## Out of scope
- Text-to-speech, voice-changer pads, and viewer-triggered pads (channel points/bits). Those
  can build on this later.
- Downloading sounds from online soundboard sites.
- Placing a visual by dragging it on the preview, and reordering pads by dragging (the nine
  places and move buttons cover it for now).

## Impact
- Affected specs: `soundboard` (new capability, including control from macros and remote API).
- Affected code: `crates/estream-project` (pads in the setup, `.clutchsound` export/import),
  `crates/estream-engine` (`SetSoundboard` command), `crates/estream-media` (Soundboard mixer
  source and keyed voices, shared with the event sound player), `crates/estream-automation`
  (pad hotkeys and macro steps), `crates/estream-api` (hotkey list and vendor requests),
  `apps/estream/src/overlay` (effects page), `apps/estream/ui/soundboard.slint` (grid and
  editor), `deck.slint`, `app.slint`, `automation.slint`, `apps/estream/src`.
- Shared work: branch `add-soundboard`.
