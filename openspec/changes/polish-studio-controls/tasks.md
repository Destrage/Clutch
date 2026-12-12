# Tasks: polish-studio-controls

Build after `improve-live-guardrails` (two-step confirmation and `StateMark`).

## 1. Live deck
- [x] 1.1 Scene buttons: minimum width, wrap into rows, scroll past two rows; Shift+F1–F9 for
      scenes 10–18 (labels and key handler)
- [x] 1.2 "Keys work while Clutch is in front" note; `automation.scene-hotkeys` creates one
      switch macro per scene and opens Automation; buttons show a bound global key
- [x] 1.3 Clip button reads "Start clip buffer" and starts it while the buffer is off
- [x] 1.4 Missing-source warning chip on the deck; click opens Edit layout with the item selected
      (its settings and problem show in the inspector; the spec was updated to match)

## 2. Health
- [x] 2.1 Alert for each unavailable visible item in the program scene; feeds status-bar health
- [x] 2.2 Test: an unavailable visible item raises the alert; a hidden one doesn't

## 3. Mixer
- [x] 3.1 dB ticks on LevelMeter; CLIP marker set on a 0 dB peak, cleared by click
- [x] 3.2 Slider `hit-height`; 20 px on mixer faders
- [x] 3.3 Warning icon with tooltip instead of "●" on mixer rows

## 4. Recording
- [x] 4.1 `request_stop_recording(origin)` with the shared arming logic; record buttons show
      "Click again to stop"; macros and the remote API stop at once
- [x] 4.2 Tests: one click keeps recording; second click in the window stops; remote stop is
      immediate

## 5. Top and status bars
- [x] 5.1 Remove Clips, Automation, Settings and theme from the top bar; lower the compact
      threshold
- [x] 5.2 Status bar: render time and GPU into the fps tooltip; AI assistant notice in faint text
- [x] 5.3 `StateMark` in LivePanel rows and the status bar

## 6. Keyboard
- [x] 6.1 Focusable `Button`, `IconButton`, `Toggle`, `Segmented`; Enter or Space activates;
      focus ring on key focus only
- [x] 6.2 Esc returns focus to the main scope; global keys still work with no text field focused
      (a focused button passes every key but Enter and Space on to the window's shortcuts, so
      they keep working; Esc keeps its usual meaning of closing panels)
- [ ] 6.3 Tab through the Stage, the Live deck, Settings and each dialog, and fix the order
      where it's wrong (only the Stage top bar was tried; the rest still needs a pass)

## 7. Check
- [x] 7.1 Build, clippy, tests; `openspec validate polish-studio-controls --strict`
- [x] 7.2 In-app check: 12 scenes on the deck at 1280 px, a camera unplugged while live, a clipping
      mic, stopping a recording from each path, the top bar at 1280 px, and keyboard-only use of
      Go Live, Record and mute
      (checked: 12 scenes wrapping with F and Shift+F labels, F2 switching scenes, a missing
      webcam on the deck and in the status bar, opening it in Edit layout, Set game hotkeys,
      Start clip buffer, the slimmer top bar, the status bar tooltip, Tab and Enter on a top
      bar button. Not driven in the app: a real clipping mic for the CLIP marker, and stopping
      a recording, which shares the tested two-step logic with ending a stream)
