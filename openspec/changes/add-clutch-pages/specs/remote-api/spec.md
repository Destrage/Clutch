## ADDED Requirements

### Requirement: Stream Info over the API
The remote API and MCP SHALL list the open setup's shared stream info, set a value, start a
countdown for minutes or to a time, stop a countdown, and reload a browser source by name.

#### Scenario: Agent sets tonight's game
- **WHEN** an MCP client sets "game" to Apex
- **THEN** every page and text source using "game" shows Apex

#### Scenario: Unknown name
- **WHEN** a client reloads a source name that doesn't exist
- **THEN** the call fails with a message naming the missing source
