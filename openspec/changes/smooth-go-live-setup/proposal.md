# Change: Sign in to go live, a check before going live, and clearer sound and alerts

## Why
A first-time streamer review found friction between "I want to stream" and a working stream:

- **The Go Live box only takes a pasted key.** Signing in, which fills the key by itself, is
  three screens away in Settings → Stream, and its hint only mentions chat and viewer counts.
- **Nothing checks before going live.** A missing game capture or a muted microphone is found by
  viewers, not by the streamer.
- **The tour gives the wrong instruction.** It says "Click a knob to mute"; muting is a
  double-click.
- **Clipping is hidden.** The CLIP marker is only in the full mixer, not on the knobs everyone
  sees.
- **Alerts fail silently.** Twitch follows, subs and raids need the connected account. Without
  one, the Alerts source shows nothing and nothing says why.

## What Changes
- **Sign in from the Go Live box:** once a platform is picked, step 2 leads with "Sign in with
  Twitch" (YouTube, Kick), with "or paste your stream key" below it. It runs the existing account
  sign-in, shows Twitch's code in the box, and fills the key when it's done. With the account
  already connected, the button reads "Use my Twitch account (name)" and fills the key at once.
- **Check before going live:** when Go Live is started from the app and something is wrong, a
  box asks "Go live anyway?" and lists the problems in plain words: unavailable visible sources in
  the scenes going live ("Game: Waiting for a game…"), "No microphone in this setup", or "Your
  microphone is muted". Buttons: Fix it (closes the box) and Go live anyway. With nothing wrong,
  no box appears. The remote API, macros and the MCP server go live without it.
- **Tour text:** "Double-click a knob to mute".
- **Clipping on the knobs:** a knob whose source peaked at 0 dB shows a red dot; its hint says
  "Too loud: viewers hear distortion. Drag it down, or add a Limiter." Clicking the dot clears
  it, like the mixer's CLIP marker (the same flag).
- **Alerts without an account:** the Alerts source's settings show "Alerts need a connected
  account. Connect Twitch, YouTube or Kick in Settings → Stream." with an Open Settings button,
  while no account is connected. The account row's hint also says connecting fills in the stream
  key and turns on alerts.

## Impact
- Affected specs: onboarding (Two-Step Go Live modified; new: Check before going live),
  studio-ui (new: Clipping on sound knobs), overlays (new: Alerts without a connected account).
- Affected code: `apps/estream/ui/golive.slint` (GoLiveDialog), `apps/estream/src/app.rs`
  (quick Go Live sign-in, the check, knob clip clearing, alerts note),
  `apps/estream/ui/overlays.slint` (the check's box, account hint), `apps/estream/ui/sound.slint`
  (knob dot and hint), `apps/estream/src/tour.rs`, `apps/estream/src/overlay/alerts.rs` or the
  inspector (the note).
- Related pending changes: `refine-sound-controls` (sound knobs) and `add-stream-alerts` (the
  Alerts source) are not archived yet, so this change adds requirements instead of modifying
  theirs.
- No settings or saved-file format changes.
