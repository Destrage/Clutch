## MODIFIED Requirements

### Requirement: Macros
The system SHALL let users define named macros, shared by every setup or kept to one (see Shared
Macros). Each macro SHALL hold an ordered list of steps: switch scene, show/hide/toggle a source,
mute/unmute/toggle a source, start/stop/toggle an output, save a replay, studio transition, run
any command palette action, and wait. Macros SHALL run without freezing the studio, and every
change they make SHALL go through the command bus.

#### Scenario: Run now
- **WHEN** the user runs a macro "BRB" (switch to "Be right back", mute "Mic")
- **THEN** the program switches to "Be right back" and "Mic" is muted

#### Scenario: Wait step
- **WHEN** a macro switches to "Intro", waits 5 s, then switches to "Game"
- **THEN** "Game" goes on program about 5 s after "Intro"

## ADDED Requirements

### Requirement: Shared Macros
Shared macros SHALL be kept in one file outside the setups and appear in every setup. Their steps
and scene triggers SHALL be matched to the open setup's scenes and sources by name. A step or
trigger whose scene or source the open setup doesn't have SHALL be skipped when the macro runs,
and the macro SHALL show which scene or source it needs. Macros that existed before sharing SHALL
start as "Only in this setup".

#### Scenario: Made once, runs everywhere
- **WHEN** the user makes a macro "Replay on live" in setup "General" and opens setup "Apex"
- **THEN** "Replay on live" is listed in "Apex" and starts the replay buffer when going live

#### Scenario: Scene matched by name
- **WHEN** a shared macro switches to "BRB" and both setups have a scene named "BRB"
- **THEN** running it in either setup puts that setup's "BRB" on program

#### Scenario: Scene missing
- **WHEN** a shared macro switches to "BRB" and the open setup has no scene "BRB"
- **THEN** the macro shows "Needs scene BRB", and running it skips that step and runs the rest

#### Scenario: Setup-only macro
- **WHEN** the user marks a macro "Only in this setup" in "Apex" and opens "General"
- **THEN** the macro is not listed in "General" and is still listed in "Apex"
