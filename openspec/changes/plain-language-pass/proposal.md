# Change: Plain language for first-time streamers

## Why
A first-time streamer review found the studio explains itself in engineer's terms:

- **The tour starts with the abstract parts.** Its first two steps explain Setups and Canvases
  before Scenes, Sources and Sound, which are what a new streamer needs on day one.
- **Top-bar icons don't say what they do.** "Reactions", "Variables: values your scenes show",
  "Start replay buffer" and "Destinations" assume the user already knows the terms.
- **Settings hints read like a server manual.** "rtmp(s)://, srt://, rist:// or https://
  (WHIP)", "Destinations with identical video and audio settings share one encoder", "keep the
  total below ~75% of your upload speed", "Lower is better; 18–24 is visually lossless", and no
  hint at all on Rate control, Keyframe interval or the stream's audio track.
- **YouTube options aren't explained.** Latency, Auto-start, Auto-stop and Made for kids have no
  hint.
- **Small jargon:** "COPY TO CANVAS" in small caps, and "no system keyring is running".

## What Changes
- **Tour order:** Scenes, Sources, Preview, Settings for what you select, Sound, Record and clip,
  then Setups and Canvases ("when you want more"), then Go Live. Texts unchanged otherwise.
- **Top-bar tooltips say what each does:** for example "Reactions: sounds and clips you play on
  stream with a click or a hotkey", "Variables: names, titles and counters your scenes show",
  "Start replay buffer: keeps the last moments so Clip that can save them", "Where you stream:
  Twitch, YouTube, Kick and more".
- **Plain hints** on the stream settings (Server, Encoder, Bitrate, Audio track to stream) and
  recording settings (Rate control, Keyframe interval, Quality). The Bitrate hint points to
  Settings → Performance → Optimize for this PC, which tests the upload and picks one.
- **YouTube options explained** in the Go live window: a line under Latency, and tooltips on
  Auto-start, Auto-stop and Made for kids.
- **Wording:** "COPY TO CANVAS" becomes "Copy this scene to"; the keyring note says the key won't
  be saved because no password store (keyring) is running on this computer.

## Impact
- Affected specs: onboarding (Guided Tour order modified), studio-ui (new: Plain hints for
  technical settings).
- Affected code: `apps/estream/src/tour.rs`, `apps/estream/ui/panels.slint` (TopBar tooltips),
  `apps/estream/ui/overlays.slint` (settings hints), `apps/estream/ui/golive.slint` (YouTube
  hints, keyring note), `apps/estream/ui/stage.slint` (copy menu title), and the Toggle widget if
  it needs a tooltip.
- Text only, apart from the tour order. No settings or saved-file changes.
