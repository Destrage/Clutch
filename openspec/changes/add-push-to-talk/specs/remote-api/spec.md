## ADDED Requirements

### Requirement: Push to Talk Over MCP
MCP SHALL report whether each audio source has push to talk (mode, key, release delay) and SHALL
offer `set_push_to_talk` to turn it on or off and set its key and delay, as one undo step. No
remote request SHALL hold the key or open the gate.

#### Scenario: Turning it on
- **WHEN** an assistant calls set_push_to_talk for "Mic" with key "V"
- **THEN** push to talk is on for Mic with key V and the default 200 ms delay

#### Scenario: Nothing opens the mic remotely
- **WHEN** an assistant asks to talk through the microphone
- **THEN** there is no tool that opens the push to talk gate
