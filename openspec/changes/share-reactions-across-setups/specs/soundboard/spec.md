## MODIFIED Requirements

### Requirement: Soundboard Pads
The system SHALL offer a board of named pads, called "Reactions" in the app, on the Live deck
and as a studio dock. Each pad SHALL have a name, an icon and a colour, and SHALL play a sound,
show a visual effect, or both when clicked or when its hotkey is pressed. Pads SHALL be
grouped into pages and editable without leaving the deck, in an editor that leaves the canvas
visible.

#### Scenario: Sound and visual
- **WHEN** the user clicks an "Air horn" pad with a sound and a confetti WebM set to the top of the canvas
- **THEN** the sound plays on stream and in the user's monitoring, and the confetti appears over every scene at the top for its set duration

#### Scenario: Visual only
- **WHEN** a pad has a GIF and no sound
- **THEN** clicking it shows the GIF and plays nothing

#### Scenario: MP4 video
- **WHEN** a pad's visual is an H.264 MP4
- **THEN** it is shown on the canvas like a WebM

#### Scenario: Add from files
- **WHEN** the user drops three MP3 files on Clutch while the soundboard is open
- **THEN** three pads are added, named after the files

## ADDED Requirements

### Requirement: Shared Reactions
Pages of pads SHALL be shared by every setup, unless set to "Only in this setup", which keeps
a page with the setup it was made in.

#### Scenario: Shared by every setup
- **WHEN** the user adds a pad in "General" and opens "Apex"
- **THEN** the pad is on the board in "Apex"

#### Scenario: Only in this setup
- **WHEN** the user sets the "Apex callouts" page to "Only in this setup" in "Apex" and opens "General"
- **THEN** "General" doesn't show that page, and "Apex" still does

#### Scenario: Updating from per-setup pads
- **WHEN** Clutch starts for the first time with shared reactions and two setups each have pads on a "Sounds" page
- **THEN** one shared "Sounds" page holds the pads of both
