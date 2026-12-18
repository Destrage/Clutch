# variables Specification

## Purpose

Where the user sees and edits the values their scenes show, such as tonight's game, a logo or a countdown.

## Requirements

### Requirement: Variables Panel Scene Filter
The Studio Variables panel SHALL offer a choice between the selected scene's variables and all of
them, starting on the selected scene. A scene uses a variable when one of its sources has a
setting bound to it or a text source's text holds its placeholder. Edits waiting for Apply and
variables added or renamed in the panel SHALL stay listed. The Automation page SHALL list every
variable.

#### Scenario: Only this scene's variables
- **WHEN** the selected scene has a text source showing `{game}` and the setup also has `logo`
- **THEN** the Studio panel lists `game` and not `logo`, and All lists both

#### Scenario: A new variable stays in view
- **WHEN** the panel is on This scene and the user adds a variable nothing uses yet
- **THEN** the panel lists it

#### Scenario: Nothing used
- **WHEN** the selected scene uses no variables and the setup has 3
- **THEN** the panel says the scene uses none and that All shows the other 3
