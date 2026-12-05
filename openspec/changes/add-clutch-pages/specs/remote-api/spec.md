## ADDED Requirements

### Requirement: Variables over the API
The remote API and MCP SHALL list the open setup's variables with their types and values,
create a variable, set one or several at once, start a countdown for minutes or to a time,
stop a countdown, and reload a browser source by name. A value that doesn't fit the type SHALL
be refused with a message.

#### Scenario: Agent sets tonight's game
- **WHEN** an MCP client sets "game" to Apex
- **THEN** every source bound to "game" shows Apex

#### Scenario: Wrong type
- **WHEN** a client sets the number variable "score" to "high"
- **THEN** the call fails saying "score" takes a number
