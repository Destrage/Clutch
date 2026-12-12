# Tasks: safer-gaming-setup

## 1. Game sound and Desktop Audio (Windows, Streaming games, game ticked)
- [x] 1.1 `build_project`: the Gameplay Game capture starts with `"audio": true`
- [x] 1.2 `build_project`: Desktop Audio starts muted in that case only
- [x] 1.3 `summary`: game row "Your game and its sound, whenever one is fullscreen or borderless";
      Desktop audio row "Desktop audio, muted (it would also send Discord and other apps)" in that
      case, "Desktop audio" otherwise

## 2. Screen capture hidden
- [x] 2.1 `build_project`: the Gameplay scene's Screen item starts hidden in that case; Linux and
      macOS keep it visible

## 3. Unavailable sources on the preview
- [x] 3.1 `preview-notice` window property and a non-clickable warning pill at the bottom centre
      of the stage
- [x] 3.2 `sample_health` sets it from `program_problems()`: first problem as "{name}: {reason}",
      plus " and N more"; empty when there are none
- [x] 3.3 `waiting_message` (auto Game capture): "Waiting for a game. Start one, or switch it to
      fullscreen or borderless"
- [x] 3.4 Unavailable-source alert advice: "Click Edit layout, then select it under Sources to
      fix it, or hide it with the eye icon."

## 4. Check
- [x] 4.1 Tests: Windows Streaming games has game audio on, Desktop Audio muted and the Screen
      item hidden; with the game unticked, Desktop Audio is unmuted and the Screen visible; other
      purposes unchanged; notice text for one and several problems
- [x] 4.2 `cargo test`, `cargo clippy`, scoped `cargo fmt -p`; clean build output
- [x] 4.3 In-app check: a new Streaming games setup shows the notice before a game starts, the game
      is heard once a fullscreen game runs, and a Discord call is not
