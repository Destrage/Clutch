## MODIFIED Requirements

### Requirement: Guided Tour
The system SHALL offer a guided tour that highlights, in order, scenes, sources, the preview, the
inspector, the sound mixer, recording and clips, setups, canvases, and Go Live. Each step SHALL
dim the rest of the studio and explain the highlighted part, with Back, Next, a step count and
Skip tour. A step whose part isn't on screen SHALL be skipped and not counted. Steps SHALL use
the user's own setup and canvas names. The tour SHALL not change the user's setup.

#### Scenario: Top level first
- **WHEN** a new user reaches the setups step, after the scenes, sources and sound steps
- **THEN** it highlights the setup pill, names the user's setup and explains that a setup holds everything for one kind of stream, such as one per game

#### Scenario: Single canvas
- **WHEN** the setup has a single canvas
- **THEN** the canvas step names it, explains how to add another, and the step count matches the steps shown

#### Scenario: Scenes first
- **WHEN** a new user starts the tour
- **THEN** the first step highlights the scenes and explains that scenes are layouts to switch between
