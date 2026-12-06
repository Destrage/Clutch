## ADDED Requirements

### Requirement: Conditions in Macros
Macros SHALL have an If step that checks one condition and runs its Then steps when the
condition holds, and its Otherwise steps (which may be empty) when it doesn't. Branches SHALL
hold any steps, including If steps and waits.

#### Scenario: Values follow the game
- **WHEN** a macro on Variable changes for "game" has "If game is Apex: set accent to red, otherwise set accent to blue", and "game" is applied as "apex"
- **THEN** "accent" becomes red, ignoring case, and the Otherwise steps don't run

#### Scenario: Else if
- **WHEN** an If for "game is Apex" has, in Otherwise, an If for "game is PUBG", and "game" is "PUBG"
- **THEN** only the PUBG steps run

### Requirement: Macro Conditions
A condition SHALL be one of: a variable compared with a value (is, is not, contains, is empty,
is not empty, more than, less than, is on, is off, running, stopped), a scene being on
program, or an output running. A condition that doesn't fit its variable's type, or names a
variable that doesn't exist, SHALL count as false and SHALL record a macro error.

#### Scenario: Only while live
- **WHEN** a hotkey macro has "If the stream is running: save a clip"
- **THEN** pressing the hotkey off air does nothing, and on air saves a clip

#### Scenario: Wrong kind of test
- **WHEN** an If checks whether a text variable is more than 3
- **THEN** its Otherwise steps run and the macro shows an error that says why

#### Scenario: Old macros
- **WHEN** a setup saved before this change is opened
- **THEN** its macros load and run as before

### Requirement: Steps From Newer Versions
A macro step of a type this version doesn't know SHALL NOT stop the setup or its other macros
from loading. The macro SHALL load but SHALL NOT run, showing an error that says it has a step from a
newer version of Clutch, and the step SHALL be saved back unchanged.

#### Scenario: Setup from a newer Clutch
- **WHEN** a setup has a macro with a step type this version doesn't know
- **THEN** the setup and its other macros load, that macro doesn't run and says why, and saving keeps the step

### Requirement: Picking Variable Names
Wherever the macro editor asks for a variable or countdown name (the Set variable, Start
countdown and Stop countdown steps, an If that checks a variable, and the Variable changes and
Countdown ends triggers), the field SHALL list the names it can take, and typing SHALL narrow
the list to the names that contain what's typed, in any case. The editor's rows SHALL fit its
width, so it never scrolls sideways.

#### Scenario: Picking from the list
- **WHEN** the user clicks the name field of a Set variable step
- **THEN** every variable of the setup is listed, and clicking one fills the field

#### Scenario: Typing narrows the list
- **WHEN** the user types "ga" in the field
- **THEN** only names containing "ga" are listed, and Enter takes the first of them
