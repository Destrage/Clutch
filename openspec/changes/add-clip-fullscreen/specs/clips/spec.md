## ADDED Requirements

### Requirement: Fullscreen Clip Playback
The Clips view SHALL show the selected clip or recording over the whole screen, from a button in
the player, the F key or a double-click on the picture, with play/pause, seeking, time and volume.
While playing, the controls and the pointer SHALL hide after a short time without pointer movement.
Leaving fullscreen SHALL restore the window as it was and keep the playback position.

#### Scenario: Watch a clip in fullscreen
- **WHEN** a clip is playing and the user presses F
- **THEN** the clip fills the screen and keeps playing from the same position

#### Scenario: Leave with Esc
- **WHEN** a clip is in fullscreen and the user presses Esc
- **THEN** the window returns to its earlier size and the Clips view is still open

#### Scenario: Delete key in fullscreen
- **WHEN** a clip is in fullscreen and the user presses Delete
- **THEN** nothing is deleted

### Requirement: Clip Details Stay Reachable
Audio tracks, tags and tag suggestions in the clip details SHALL wrap onto further lines when they
don't fit the pane, and the details SHALL scroll when they are taller than the window.

#### Scenario: Many audio tracks
- **WHEN** the selected clip has more audio tracks than fit on one line
- **THEN** the remaining tracks are shown on the next lines and can be chosen

#### Scenario: Before playing
- **WHEN** the user selects a clip that has not been played yet
- **THEN** its audio tracks and the current volume are shown
