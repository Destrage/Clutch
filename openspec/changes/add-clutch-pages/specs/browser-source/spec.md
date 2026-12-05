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

### Requirement: Page Inputs
When a page folder holds a valid `clutch.json`, its inputs SHALL show as settings of the browser
source, each with a fixed value or bound to a variable, and their values SHALL reach the page
when it connects and on every change, without reloading it. Connect to variables SHALL bind
each input that suggests a variable name, creating missing variables. A broken `clutch.json`
SHALL show one error and SHALL NOT stop the page loading.

#### Scenario: Template in any setup
- **WHEN** a page's "Game" input suggests "game", and the user presses Connect to variables in a setup without it
- **THEN** a text variable "game" is created and the input is bound to it

#### Scenario: Broken input list
- **WHEN** `clutch.json` has a syntax error
- **THEN** the Inspector says so and the page still shows

### Requirement: Pages Setting Variables
A served page SHALL receive every variable on connect and on change. When its source allows it
(off by default), a page SHALL be able to set a variable; a value that doesn't fit the type, or
a page not allowed to, SHALL be refused with an error message to the page.

#### Scenario: Not allowed
- **WHEN** a page whose source doesn't allow it sets "score"
- **THEN** "score" keeps its value and the page receives an error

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
