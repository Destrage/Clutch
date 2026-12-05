## ADDED Requirements

### Requirement: Stream Variables
A setup SHALL keep a list of named, typed variables: text, number, on/off, color, file, choice,
list and countdown. A variable marked shared SHALL have the same value in every setup. Built-in
read-only values `uptime`, `time`, `title` and `category` SHALL be available like variables.
Adding, changing and removing variables SHALL be commands that can be undone.

#### Scenario: Shared handle
- **WHEN** the user marks the "handle" variable shared and opens another setup
- **THEN** that setup has "handle" with the same value

#### Scenario: Old setup
- **WHEN** a setup saved before variables existed is opened
- **THEN** it opens unchanged with no variables

### Requirement: Binding Source Settings
Any setting of any source SHALL be able to be bound to a variable of a fitting type. The source
SHALL get the variable's value in place of the setting's own, and SHALL update when the variable
changes. Unbinding, or removing the variable, SHALL return the setting to its own value. The
Inspector SHALL offer binding on every setting, and making a new variable from a setting.

#### Scenario: Bind an image
- **WHEN** an image source's file is bound to the "logo" variable and "logo" is changed to another picture
- **THEN** the image source shows the new picture

#### Scenario: Make a variable from a setting
- **WHEN** the user chooses Make a variable from this on a text source's text
- **THEN** a text variable holding that text exists and the setting is bound to it

### Requirement: Variables Panel
The studio SHALL have a Variables dock listing every variable with an editor for its type.
Edits SHALL be held until Apply, which changes all of them at once as one undo step; Revert
SHALL drop them. Countdowns SHALL start (for minutes or to a clock time) and stop at once.

#### Scenario: Apply updates both canvases
- **WHEN** a horizontal and a vertical page are bound to "game", the user types Apex and presses Apply
- **THEN** both pages show Apex together

#### Scenario: Revert
- **WHEN** the user edits two variables and presses Revert
- **THEN** nothing on screen changes and the panel shows the applied values

### Requirement: Countdowns
A countdown variable SHALL store its end time, so every page and text showing it shows the same
remaining time. It SHALL start for minutes or to a clock time (tomorrow if past) and stop. When
one reaches zero, Clutch SHALL raise Countdown ends once.

#### Scenario: Count to a time
- **WHEN** the user starts "start" to 21:00 at 20:52
- **THEN** every page and text using it shows 08:00 counting down
