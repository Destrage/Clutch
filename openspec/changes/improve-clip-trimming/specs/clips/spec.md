## ADDED Requirements

### Requirement: Trim Controls Within Reach
The clip details SHALL show the trim controls directly under the player, and SHALL show a scroll
indicator when the details are taller than the pane.

#### Scenario: Clip with many tracks
- **WHEN** the user selects a clip with many audio tracks in a 1440 × 900 window
- **THEN** the trim controls are visible without scrolling

### Requirement: Trim Keys
In the Clips view and its fullscreen player, I SHALL set the trim start and O the trim end to the
playback position, except while a text field has the keyboard. The seek bar SHALL mark the kept part
when it is shorter than the clip.

#### Scenario: Trim with the keys
- **WHEN** the user presses I at 0:05 and O at 0:12
- **THEN** the trim runs from 0:05 to 0:12 and the seek bar marks that part

#### Scenario: Typing a title
- **WHEN** the user types a title containing "i" and "o"
- **THEN** the trim doesn't change
