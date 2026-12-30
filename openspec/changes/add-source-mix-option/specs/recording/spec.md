## ADDED Requirements

### Requirement: Source Recordings Without the Full Mix
Settings → Recording SHALL have an "Include the full mix" switch for sources recorded to their own files, on
by default. While it is off, the file of a source with sound of its own SHALL carry that sound as its only
audio track. A source without sound of its own SHALL get the full mix whether the switch is on or off.
Changing the switch SHALL NOT affect files already being recorded, recordings of a canvas or the replay
buffer.

#### Scenario: Only the game's sound
- **WHEN** the switch is off and a game capture with sound is recorded to its own file
- **THEN** the file has one audio track, with only the game's sound

#### Scenario: Webcam
- **WHEN** the switch is off and a webcam without sound is recorded to its own file
- **THEN** its file has the full mix as its only track

#### Scenario: Settings from an earlier version
- **WHEN** settings saved before the switch existed are loaded
- **THEN** the switch is on and both tracks are written
