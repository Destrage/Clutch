# Tasks: smooth-go-live-setup

## 1. Sign in from the Go Live box
- [ ] 1.1 GoLiveDialog step 2: "Sign in with <platform>" (or "Use my <platform> account
      (name)" when connected) above "or paste your stream key"
- [ ] 1.2 Run the existing Twitch / YouTube / Kick sign-in from the box; show Twitch's code and
      an Open page button in the box; Cancel stops the sign-in
- [ ] 1.3 When signed in, fill the key from the account (as Get stream key does) and show who is
      signed in; errors show in the box's message line

## 2. Check before going live
- [ ] 2.1 Problems for the scenes going live: unavailable visible sources, no microphone, every
      microphone muted
- [ ] 2.2 "Go live anyway?" box with the list, Fix it and Go live anyway
- [ ] 2.3 Run it for Go Live from the app (button, quick box, hotkey, palette); not for the
      remote API, macros or the MCP server

## 3. Sound
- [ ] 3.1 Tour: "Double-click a knob to mute"
- [ ] 3.2 Knob: red dot from the existing `clipped` flag; hint "Too loud: viewers hear
      distortion. Drag it down, or add a Limiter."; clicking the dot clears it

## 4. Alerts
- [ ] 4.1 Alerts source settings: note and Open Settings button while no account is connected
- [ ] 4.2 Account row hint mentions filling in the stream key and alerts

## 5. Check
- [ ] 5.1 Tests: the check's problem list (none, unavailable source, no mic, all mics muted, some
      muted); the button label with and without a connected account
- [ ] 5.2 `cargo test`, `cargo clippy`, scoped `cargo fmt -p`; clean build output
- [ ] 5.3 In-app check: sign in to Twitch from the Go Live box; the check box with a muted mic;
      the knob dot after a loud peak; the alerts note without an account
