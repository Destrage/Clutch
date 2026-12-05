## ADDED Requirements

### Requirement: Pages Served by Clutch
A browser source showing a local HTML file SHALL be able to have Clutch serve it and the files
in its folder over a loopback `http` address that needs the install's token. This SHALL be on
when the user turns it on, or when the folder holds a `clutch.json`. Only files inside the
folder SHALL be served. Relative links in the page SHALL resolve within the folder.

#### Scenario: Page with its own files
- **WHEN** the user picks a local page that links `style.css` and `assets/logo.png`, with Serve through Clutch on
- **THEN** the page shows with its style and logo

#### Scenario: Path outside the folder
- **WHEN** a request for the page asks for `../settings.json`
- **THEN** the server answers 404 and serves nothing outside the folder

#### Scenario: Audio analysis in a page
- **WHEN** a page Clutch serves plays its own music file through Web Audio and reads its frequency data
- **THEN** the data follows the music instead of being silent

### Requirement: Page Fields
When a page folder holds a valid `clutch.json`, the Inspector SHALL show the fields it lists
(text, number, on/off, color, image, choice, list, date and time, countdown) and SHALL send
their values to the page when it connects and whenever one changes, without reloading it. A
`clutch.json` that can't be read SHALL show one error in the Inspector and SHALL NOT stop the
page from loading.

#### Scenario: Edit a field live
- **WHEN** the user changes the "Game tonight" field from PUBG to Apex
- **THEN** the page shows Apex within a second, without reloading

#### Scenario: Broken field list
- **WHEN** `clutch.json` has a syntax error
- **THEN** the Inspector says so and the page still shows

### Requirement: Shared Stream Info
A setup SHALL keep named shared values (text, number, countdown). A page field tied to a shared
value SHALL read and change that value, so every page and canvas of the setup that uses it shows
the same thing. The live panel SHALL list the setup's shared values for editing. Changes SHALL
be commands that can be undone.

#### Scenario: Both canvases update together
- **WHEN** a setup has a horizontal and a vertical Starting Soon page both tied to "game", and the user sets it to Apex
- **THEN** both pages show Apex

#### Scenario: Undo
- **WHEN** the user changes "game" and presses Undo
- **THEN** the previous game shows again on every page

### Requirement: Countdowns
A countdown SHALL be stored as an end time and SHALL be started for a number of minutes or to a
clock time, and stopped. Every page and text source showing it SHALL show the same remaining
time. When a countdown reaches zero, Clutch SHALL raise a Countdown finished event once.

#### Scenario: Start five minutes
- **WHEN** the user starts the "start" countdown for 5 minutes
- **THEN** every page using it shows 05:00 counting down, in step with each other

#### Scenario: Count to a time
- **WHEN** the user starts it to 21:00 at 20:52
- **THEN** pages show 08:00 counting down

### Requirement: Live State for Pages
Clutch SHALL tell each page source, over its WebSocket, whether its item is on air and on which
canvas and size, the stream and recording state with start time, each scene transition with its
switch point, and, when the page asks, the level and a coarse spectrum of a named source or
canvas mix at about 30 times a second. Audio data SHALL only be produced while a page asks.

#### Scenario: Scene goes on air
- **WHEN** the scene holding a page is switched to
- **THEN** the page receives that it is on air before the transition's switch point

#### Scenario: Visualizer follows real audio
- **WHEN** a page asks for the spectrum of the Music source and the music is muted
- **THEN** the page receives silent bands

### Requirement: Off-Air Pages
A browser source SHALL offer "Slow down when off air", on by default for pages Clutch serves:
while no canvas shows it (after the scene transition) the page renders at 1 frame per second,
and at its set rate again as soon as it is on air or in the Preview. It SHALL also offer "Reload when shown", which reloads the page each time its
item goes on air.

#### Scenario: Off air
- **WHEN** the scene of a page Clutch serves is not on air on any canvas
- **THEN** the page renders at 1 frame per second

#### Scenario: Back on air
- **WHEN** the scene is switched to
- **THEN** the page renders at its set frame rate from the first frame of the transition

### Requirement: Reload as a Command
Reloading a browser source SHALL be a command available to the Inspector, macros, the remote
API and MCP. It SHALL reload the page without recreating the source.

#### Scenario: Reload from MCP
- **WHEN** an MCP client calls reload for the browser source "Starting Soon"
- **THEN** that page reloads and its item keeps its place
