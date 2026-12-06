## ADDED Requirements

### Requirement: Cycling Variables
A macro step SHALL move a variable to its next or previous value and set it at once: a choice
to its next (or previous) option, wrapping around at the ends, and an on/off variable to the
other state. A variable of any other type SHALL be left as it is, with an error that says why,
and the macro SHALL go on to its next step.

#### Scenario: Hotkey cycles the game
- **WHEN** `game` is a choice of Apex, PUBG and Valorant, set to Valorant, and the user presses the hotkey of a macro with "Next option `game`"
- **THEN** `game` becomes Apex, and macros triggered by `game` changing run

#### Scenario: Previous option
- **WHEN** `game` is Apex and a "Previous option `game`" step runs
- **THEN** `game` becomes Valorant

#### Scenario: Not a choice
- **WHEN** a "Next option" step runs on a text variable
- **THEN** the variable is unchanged, the macro shows that only choices and on/off variables can be cycled, and its next step runs
