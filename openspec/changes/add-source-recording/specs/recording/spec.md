## ADDED Requirements

### Requirement: Record a Source
The user SHALL be able to record a single source to a file of its own, by itself or next to a recording
or stream. The file SHALL show the whole source with its filters and nothing else, also while the source is
hidden or cropped on the canvas. At most four sources SHALL be recorded at once. Recording a source SHALL
NOT add a canvas or change the project.

#### Scenario: Clean gameplay next to the recording
- **WHEN** the user records the canvas and also picks Record this source on the game capture
- **THEN** a second file shows only the game, without the webcam and overlays

#### Scenario: Hidden source
- **WHEN** a recorded webcam is hidden on the canvas
- **THEN** its file keeps showing the webcam

#### Scenario: By itself
- **WHEN** nothing is recording and the user picks Record this source on the webcam
- **THEN** only the webcam is recorded

#### Scenario: Fifth source
- **WHEN** four sources are being recorded and the user starts another
- **THEN** it doesn't start and a message gives the limit

### Requirement: Sources Recorded With Every Recording
Each source SHALL have a "Record with every recording" switch, off by default and saved with the source.
Starting a recording SHALL also record every source with the switch on, and stopping it SHALL stop those.
Files that start together SHALL line up to within one frame.

#### Scenario: Record button
- **WHEN** the webcam has the switch on and the user starts a recording
- **THEN** a canvas file and a webcam file are written, and the same moment is at the same time in both

#### Scenario: Camera unplugged
- **WHEN** a source with the switch on has no picture when the recording starts
- **THEN** the canvas is recorded and a message says that this source isn't

#### Scenario: Started by itself
- **WHEN** a source was started with Record this source and the user stops the normal recording
- **THEN** that source keeps recording until it is stopped

### Requirement: Source Recording Sound
A source's file SHALL carry the source's own sound first, after its filters, volume and mute, and then the
full mix of the recorded canvas. The own sound SHALL NOT depend on the source being shown. A source without
sound SHALL get the full mix alone.

#### Scenario: Game capture
- **WHEN** a game capture with sound is recorded
- **THEN** the first track holds only the game's sound and the second one the full mix

#### Scenario: Webcam
- **WHEN** a webcam without sound is recorded
- **THEN** its file has the full mix as its only track

#### Scenario: Muted
- **WHEN** the source is muted during the recording
- **THEN** its own track is silent for that time

### Requirement: Source Recording Picture
A source SHALL be recorded at its own size and the frame rate of the recorded canvas by default. Settings →
Recording SHALL offer 1080p and 720p, half the frame rate, and a background color for transparent parts,
black by default. The picture SHALL never be enlarged, and its size SHALL stay the same for the whole file.

#### Scenario: Window resized
- **WHEN** a recorded window becomes smaller
- **THEN** the file keeps its size and the window is fitted into it

#### Scenario: Camera with half the frames
- **WHEN** a 30 fps camera is recorded next to a 60 fps canvas
- **THEN** its file has 30 frames per second

### Requirement: Source Recording Ends Safely
A source that loses its device SHALL be recorded as black until it is back. Deleting a source that is being
recorded SHALL finish its file. Neither SHALL affect other recordings or streams.

#### Scenario: Cable pulled
- **WHEN** a recorded camera is unplugged and plugged in again
- **THEN** its file has black for that time and then the camera again

#### Scenario: Deleted
- **WHEN** the user deletes a source that is being recorded
- **THEN** its file up to that moment can be played and the normal recording goes on
