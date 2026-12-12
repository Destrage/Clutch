# Change: A Gaming setup that keeps private things off the stream

## Why
A first-time streamer review of the "Streaming games" setup on Windows found two ways it can put
private things on stream without warning, and one moment where the stream goes black with no
explanation:

- **Voice chat on stream.** The Gameplay scene's Game capture has "Capture audio" off, because
  Desktop audio carries the game. Desktop audio carries everything the PC plays, so a Discord call
  with friends goes out on stream. The wizard row only says "Desktop audio".
- **The desktop on stream.** The Gameplay scene has a Screen capture under the Game capture, as a
  fallback. Before the game starts, and after it closes, viewers see the whole desktop with the
  cursor: notifications, messages, the browser.
- **Unexplained black screen.** When a visible source is unavailable (most often "Waiting for a
  fullscreen game or app"), the reason only shows in the health indicator, the Stats panel and a
  hover hint in the Sources list. The preview, where the user is looking, says nothing.

## What Changes
- **Game sound from the game (Windows, Streaming games, game ticked):** the wizard's Game capture
  starts with "Capture audio" on, so it carries only the game's sound. Desktop Audio is still
  added but starts muted. The wizard rows say so: "Your game and its sound, whenever one is
  fullscreen or borderless" and "Desktop audio, muted (it would also send Discord and other apps)".
- **Screen capture hidden (same case):** the Gameplay scene keeps its Screen capture but starts it
  hidden. Until a game is captured, viewers see an empty canvas instead of the desktop.
- **Unavailable sources on the preview:** when a visible source in the program scene is
  unavailable, a notice at the bottom of the stage names it and gives its reason, with "and N
  more" when there are several. It goes away when the source is back or hidden.
- **Plainer wording:** the auto Game capture waits with "Waiting for a game. Start one, or switch
  it to fullscreen or borderless". The unavailable-source alert's advice says where to click:
  "Click Edit layout, then select it under Sources to fix it, or hide it with the eye icon."

Other purposes, other platforms, and setups made from templates without the wizard's Game capture
are unchanged. Existing setups are not touched.

## Impact
- Affected specs: onboarding (Purpose-Based First Run scenario; new: Gaming Setup Keeps Private
  Things Off Stream), video-sources (Asking about game capture sound: the first-run exception),
  studio-ui (new: Unavailable sources on the preview).
- Affected code: `apps/estream/src/presets.rs` (`build_project`, `summary`, tests),
  `apps/estream/src/app.rs` (`sample_health`, the unavailable-source advice),
  `apps/estream/ui/app.slint` (`preview-notice` and its pill),
  `crates/estream-capture/src/windows/capture.rs` (`waiting_message`).
- Reverses part of the archived `ask-game-capture-audio` change, which turned the first-run Game
  capture's audio off because Desktop audio carried the game.
- No settings or saved-file format changes.
