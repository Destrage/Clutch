## ADDED Requirements

### Requirement: Templates over MCP
The MCP server SHALL list the templates and add one to a canvas of the open setup or as a new
setup (horizontal, vertical or both). Adding SHALL go through the command bus like adding a
template in the app, and SHALL be allowed by the same setting as other MCP tools that change the
setup.

#### Scenario: Agent sets up a stream
- **WHEN** an agent adds the Neon template to the main canvas and sets `channel` to "Destrage" and `topic` to "Ranked grind"
- **THEN** the setup has Neon's four scenes showing that channel name and topic

### Requirement: Macros over MCP
The MCP server SHALL list, read, run, save and delete macros. Saving SHALL create or replace a
macro from the same JSON the setup file uses. A macro with a step type Clutch doesn't know SHALL
be refused with a message naming the step, and nothing SHALL be saved.

#### Scenario: Agent writes a macro
- **WHEN** an agent saves a macro with a Hotkey trigger and an If step on `game`
- **THEN** the macro appears on the Automation page and runs on that hotkey

#### Scenario: Unknown step
- **WHEN** an agent saves a macro with a step of type "teleport"
- **THEN** the call fails saying "teleport" isn't a step Clutch knows, and nothing is saved

### Requirement: Transitions over MCP
The MCP server SHALL read and set the setup's scene transition (one for every canvas): its kind,
duration, "Move matching items" and the move's ease.

#### Scenario: Turn on moves
- **WHEN** an agent sets the transition to a 600 ms Fade with Move matching items on and the Spring ease
- **THEN** the next scene change moves matching items with a spring
