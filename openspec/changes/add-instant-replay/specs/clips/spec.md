## ADDED Requirements

### Requirement: Instant Replay
When Instant replay is on, its hotkey SHALL play the last chosen number of seconds of the replay
buffer on every streamed canvas, then return to live by itself. Pressing the hotkey during a
replay SHALL return to live at once. Each replay shown SHALL be saved to the clip library,
tagged Replayed.

#### Scenario: Replay and back
- **WHEN** the user presses the replay hotkey while live on the Live scene with a 10-second length
- **THEN** viewers see the last 10 seconds of the game, and then the live game again, without the user touching anything else

#### Scenario: Cut short
- **WHEN** the user presses the hotkey again halfway through
- **THEN** the live game shows at once

### Requirement: Replay Placement
A replay SHALL play either in place of the game (in the game capture item's spot, with the rest
of the scene kept) or full screen in a Replay scene entered and left with the setup's
transition. It SHALL show a Replay badge with progress, and MAY end in slow motion when chosen.

#### Scenario: Overlays stay
- **WHEN** a replay plays in place of the game
- **THEN** the camera, chat and alerts stay on screen and only the game area shows the replay

#### Scenario: Vertical canvas
- **WHEN** a setup streams a vertical canvas whose Live scene shows the game in a band
- **THEN** the replay fills that band the same way the live game does

### Requirement: Replay Sound
During a replay, the replay's game sound SHALL play, its recorded microphone SHALL be left out,
the live microphone SHALL keep going, and live game sound SHALL be lowered.

#### Scenario: Talking over the replay
- **WHEN** the streamer talks during a replay
- **THEN** viewers hear the streamer once, live, over the replay's game sound
