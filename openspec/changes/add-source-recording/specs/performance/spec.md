## ADDED Requirements

### Requirement: Source Recordings in the Encoding Load
The encoding load SHALL count each recorded source as an encode of its own size and frame rate. When starting
a source recording, or turning on "Record with every recording", would bring the load above the limit, the
studio SHALL warn and name smaller settings that fit. The user SHALL be able to go on. With an unknown
encoder speed there SHALL be no warning.

#### Scenario: Too much for the card
- **WHEN** a stream, a vertical canvas and a recording run and a 1440p game capture wouldn't fit as well
- **THEN** the user is told before it starts, with 720p or half the frame rate as a way to make it fit, and
  can record anyway

#### Scenario: Webcam on a fast card
- **WHEN** a 30 fps webcam fits within the limit
- **THEN** it starts without a question

### Requirement: Source Recordings Don't Slow Other Outputs
A source recording that can't keep up SHALL drop frames of its own file only.

#### Scenario: Slow disk or encoder
- **WHEN** the encoder of a recorded source falls behind
- **THEN** the stream and the normal recording don't wait for it, and Stats shows its dropped frames
