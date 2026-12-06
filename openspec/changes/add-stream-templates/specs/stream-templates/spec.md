## ADDED Requirements

### Requirement: Shipped Templates
Clutch SHALL ship four templates: Frost, Neon, Arena and Clean. Each SHALL provide Starting Soon,
Live, Be Right Back and Ending scenes, in a horizontal version laid out for 16:9 and a vertical
version laid out for 9:16. Templates SHALL work offline and load nothing from the internet.

#### Scenario: Vertical template
- **WHEN** the user adds Clean to a 1080x1920 canvas
- **THEN** four scenes are added whose pages are laid out for a vertical screen

#### Scenario: Offline
- **WHEN** the computer has no internet connection
- **THEN** every template page shows with its fonts and images

### Requirement: Dynamic Templates
Every text, color and image a template shows SHALL come from a stream variable of the setup:
channel name, topic, game, accent color, logo, next stream, socials, rotating lines, optional
music, and the Starting Soon and Be Right Back countdowns. Adding a template SHALL create the
variables it needs and reuse existing variables of the same name and type. An empty topic SHALL
show the stream title, and an empty game the stream category.

#### Scenario: Change the topic once
- **WHEN** a template is on both canvases and the user sets `topic` to "Ranked grind" and applies
- **THEN** every scene on both canvases that shows the topic shows "Ranked grind"

#### Scenario: Changed by a macro
- **WHEN** a hotkey macro runs "Next option" on `game`
- **THEN** the template's scenes show the new game

#### Scenario: Topic falls back to the title
- **WHEN** `topic` is empty and the stream title is "Late night Apex"
- **THEN** the Starting Soon scene shows "Late night Apex"

### Requirement: Template Moves
A template's scenes SHALL show the same camera, game, chat and name plate as matching items and
SHALL turn on "Move matching items" for the setup, so switching scenes moves those items to
their new places (with mask morphs where the shapes differ) instead of cutting.

#### Scenario: Camera glides into place
- **WHEN** the program goes from Frost's Starting Soon to Live
- **THEN** the camera moves from its centre spot to its Live corner and its circle becomes a rounded rectangle

### Requirement: Adding a Template
A template SHALL be addable from first run, from New setup (Horizontal, Vertical or Both) and to
a canvas of the open setup. Adding SHALL place the user's game capture, camera, chat and alerts
in the Live scene's spots and SHALL undo in one step. "Both" SHALL make the vertical canvas
switch scenes with the main one. Starter macros SHALL be offered and added switched off.

#### Scenario: Both orientations
- **WHEN** the user makes a new setup from Neon with Both
- **THEN** it has a 16:9 and a 9:16 canvas with the four scenes each, and switching to Live on the main canvas also switches the vertical one

#### Scenario: Undo
- **WHEN** the user adds a template to an open setup and presses Undo
- **THEN** the template's scenes, sources and new variables are gone and the setup is as before

### Requirement: Template Without a Camera
Adding a template SHALL offer "With my camera" and "No camera". With No camera, or when the
setup has no camera, each scene SHALL use the template's no-camera layout where it has one:
the camera spot and its ring are left out and the name plate, chat and text move to fill it.

#### Scenario: No camera on a vertical canvas
- **WHEN** the user adds Frost to a vertical canvas with No camera
- **THEN** no scene shows the camera or its ring, and the chat sits under the countdown with no gap where the camera was

### Requirement: Template Stinger
Each shipped template SHALL use its own stinger, a WebM with alpha under 2 MB, as its scene
transition, while matching items still move between scenes.

#### Scenario: Switch scenes with the stinger
- **WHEN** the program goes from Arena's Starting Soon to Live
- **THEN** Arena's stinger plays over the change and the scene switches at its cover point

### Requirement: Editable Template Copy
The user SHALL be able to copy a template's pages to a folder of their choice. The template's
sources SHALL then use that folder and keep their variable bindings.

#### Scenario: Customize the HTML
- **WHEN** the user copies Frost's pages and edits the copied Starting Soon page
- **THEN** the scene shows the edited page, and other setups using Frost are unchanged
