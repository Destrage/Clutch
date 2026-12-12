## ADDED Requirements

### Requirement: On-air state on the Live deck
The Live deck SHALL show the stream's state as Connecting, Live or Reconnecting (with the
reconnect attempt), each with its own word, mark and colour, and SHALL show "LIVE" only while
the stream is live. While the Stage is shown during a stream, the top bar SHALL show the same
state in an element that can't be clicked, separate from the button that ends the stream.

#### Scenario: Connecting
- **WHEN** the user goes live and the destination has not connected yet
- **THEN** the deck shows CONNECTING in amber with a ring mark, and nowhere says LIVE

#### Scenario: Reconnecting
- **WHEN** a live stream loses its connection and starts its second reconnect attempt
- **THEN** the deck shows RECONNECTING with attempt 2 in amber, and the top-bar button still
  reads End stream

### Requirement: Stream health on the Live deck
The Live deck SHALL show the total bitrate and dropped-frame percentage next to the on-air state.
When any destination is congested or failing, the deck SHALL show a filled warning in amber or red
that names the worst destination and its dropped-frame percentage. Clicking the readout or the
warning SHALL open Stats.

#### Scenario: Congested destination
- **WHEN** Twitch is dropping 4.2% of frames while YouTube is healthy
- **THEN** the deck shows a filled amber warning reading "Twitch · 4.2% dropped"

#### Scenario: Opening Stats
- **WHEN** the user clicks the warning
- **THEN** the Stats window opens

### Requirement: State not shown by colour alone
Platform chips, destination rows and stream status dots SHALL mark each state with a distinct
shape as well as a colour, and platform chips SHALL show the state's word for every state other
than live.

#### Scenario: Two platforms in different states
- **WHEN** one platform is connecting and another is reconnecting
- **THEN** their chips show different marks and the words "connecting" and "reconnecting"

### Requirement: Microphone state on the Live deck
When the program mix has at least one microphone, the Live deck SHALL show whether the
microphones are on, muted or partly muted. Clicking it, or running the "audio.mics.toggle"
action, SHALL mute every microphone if any is on, and otherwise unmute them all, as one undo step.
It SHALL show the hotkey bound to that action, if there is one.

#### Scenario: Muting from the deck
- **WHEN** the user clicks MIC ON on the deck with one microphone in the mix
- **THEN** the microphone is muted and the deck shows MIC MUTED

#### Scenario: Partly muted
- **WHEN** one of two microphones is muted and the user presses the hotkey bound to
  audio.mics.toggle
- **THEN** both microphones are muted

### Requirement: No accidental volume changes on the Live deck
On the Live deck, the mouse wheel SHALL change a sound knob's volume only while Ctrl is held.

#### Scenario: Scrolling past a knob
- **WHEN** the user scrolls the wheel over the microphone knob on the Live deck without Ctrl
- **THEN** the microphone's volume does not change

#### Scenario: Ctrl and the wheel
- **WHEN** the user holds Ctrl and scrolls up over the knob
- **THEN** the volume rises

### Requirement: Remove kept apart from Mute in the mixer
Mixer rows SHALL offer Remove in the row's menu, not as a button next to Mute.

#### Scenario: Removing from the mixer
- **WHEN** the user opens a mixer row's menu and picks Remove
- **THEN** the source is removed as before, and Ctrl+Z undoes it

### Requirement: Live deck in narrow windows
When the window is too narrow for the deck's top bar, the deck SHALL show its secondary buttons
as icons and fold the platform chips into one summary. The on-air state, the microphone state and
End stream SHALL keep their full size.

#### Scenario: Three platforms at 1000 px
- **WHEN** the window is 1000 px wide while streaming to three platforms
- **THEN** End stream is fully visible and clickable, and one chip summarises the platforms
