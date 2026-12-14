## ADDED Requirements

### Requirement: Push to Talk on Audio Inputs
An audio input SHALL have a "Push to talk" option with a global key and a release delay (200 ms
by default, 0 to 1000 ms). While it is on, the source SHALL be heard in the stream, recording and
monitoring mixes only while the key or its Talk button is held, plus the release delay. A "Push
to mute" mode SHALL do the opposite. The option SHALL be off in collections saved without it.

#### Scenario: Talking while a game has focus
- **WHEN** push to talk is on for the microphone with key V and the user holds V in a game
- **THEN** the microphone is heard on the stream until about 200 ms after V is released

#### Scenario: Older collection
- **WHEN** a collection saved before this change is opened
- **THEN** push to talk is off on every source

#### Scenario: Key already used
- **WHEN** the user picks a key that a macro hotkey already uses
- **THEN** Clutch says which macro uses it

### Requirement: Push to Talk Leaves Volume and Mute Alone
The push to talk gate SHALL sit on top of the source's volume and mute, opening and closing with a
short fade. It SHALL NOT unmute a muted source, and SHALL NOT change the saved volume or mute.

#### Scenario: A muted mic stays muted
- **WHEN** the microphone is muted and the user holds the push to talk key
- **THEN** the microphone stays silent and still shows as muted

### Requirement: Talk Button
A microphone with push to talk on SHALL show a Talk button next to its knob in the mixer and on
the Live deck. Holding the button SHALL open the microphone like holding the key. The button and
the deck's microphone state SHALL light while the microphone is open, from the key or the button.

#### Scenario: Holding the button
- **WHEN** the user presses and holds Talk on the Live deck
- **THEN** the microphone is heard and the button is lit until it is released (plus the delay)

### Requirement: Dragging Sound Knobs Sideways
A sound knob SHALL change its level when dragged left or right as well as up or down: right and up
raise it, left and down lower it. The axis with the larger movement since the press SHALL decide.

#### Scenario: Dragging right
- **WHEN** the user presses on a knob and drags 80 px to the right
- **THEN** the level rises as it would for an 80 px drag upwards

#### Scenario: A slightly diagonal drag
- **WHEN** the user drags 60 px left and 10 px up
- **THEN** the level falls

### Requirement: Resetting Sound Levels
Every sound level (mixer knob, volume, balance, sync offset and each audio filter setting) SHALL
show a reset icon while its value differs from its default, and clicking it SHALL set that level
back to its default. A source's sound settings, each audio filter and the mixer SHALL each offer a
Reset that sets every level in the group back to its default; the mixer's SHALL ask first. Each
reset SHALL be one undo step.

#### Scenario: One level
- **WHEN** the microphone's balance is 30% right and the user clicks its reset icon
- **THEN** balance returns to the middle and the icon goes away

#### Scenario: A whole filter
- **WHEN** the user clicks Reset on a compressor whose threshold and ratio were changed
- **THEN** all of the compressor's settings return to their defaults

#### Scenario: Undo
- **WHEN** the user resets the mixer and then presses Ctrl+Z
- **THEN** every volume returns to what it was before the reset
