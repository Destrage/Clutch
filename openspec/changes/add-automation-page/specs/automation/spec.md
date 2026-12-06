## ADDED Requirements

### Requirement: Automation Page
Macros and variables SHALL be edited on an Automation page with a Macros tab (the macro list and
editor) and a Variables tab (every variable, its value and its settings). The studio SHALL keep
a Variables dock for changing values, applying and reverting them and running countdowns, with
a way to open the page.

#### Scenario: Editing a macro with room
- **WHEN** the user opens Automation and selects a macro with nested If blocks
- **THEN** the editor uses the page width and every row's fields are shown without sideways scrolling

#### Scenario: New variable from the page
- **WHEN** the user adds a choice variable "game" with options Apex and PUBG on the Variables tab
- **THEN** it shows in the studio's Variables dock and in the macro editor's name lists

#### Scenario: Starting from an example
- **WHEN** the user has no macros and picks "Set variables when the game changes"
- **THEN** a macro is made with a Variable changes trigger on a variable and an If block, ready to fill in
