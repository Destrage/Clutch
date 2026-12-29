## ADDED Requirements

### Requirement: Encoding Load Without a Canvas Recording
While only sources are recorded, the encoding load SHALL count the recorded sources and SHALL NOT count a
recording of a canvas.

#### Scenario: Two sources
- **WHEN** two sources are recorded without the canvas
- **THEN** the load has two encodes for the recording
