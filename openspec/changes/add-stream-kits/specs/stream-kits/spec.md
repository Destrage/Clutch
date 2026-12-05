## ADDED Requirements

### Requirement: Shipped Stream Kits
Clutch SHALL ship three stream kits, Neon, Clean and Frost. Each SHALL provide Starting Soon,
Live, Be Right Back and Ending scenes, in a horizontal version laid out for 16:9 and a vertical
version laid out for 9:16. Kits SHALL work offline and load nothing from the internet.

#### Scenario: Pick a vertical kit
- **WHEN** the user adds the Clean kit to a 1080x1920 canvas
- **THEN** four scenes are added whose pages are laid out for a vertical screen

#### Scenario: Offline
- **WHEN** the computer has no internet connection
- **THEN** every kit page shows with its fonts and images

### Requirement: Kit Fields
Kit pages SHALL be edited through page fields and shared stream info: name, logo, accent color,
game, next stream, socials, rotating lines, an optional music file, and the Starting Soon and
Be Right Back countdowns. Values that describe the stream SHALL be shared by the setup.

#### Scenario: Rename once
- **WHEN** the user sets the name field on a kit added to both canvases
- **THEN** every scene on both canvases shows the new name

### Requirement: Adding a Kit
A kit SHALL be addable from first run, from New setup (Horizontal, Vertical or Both) and to a
canvas of the open setup. Adding SHALL place the user's existing game capture, camera, chat
overlay and alerts in the Live scene's spots, and SHALL undo in one step. "Both" SHALL make the
vertical canvas switch scenes with the main one.

#### Scenario: Both orientations
- **WHEN** the user makes a new setup from the Neon kit with Both
- **THEN** it has a 16:9 and a 9:16 canvas with the four scenes each, and switching to Live on the main canvas also switches the vertical one

#### Scenario: Undo
- **WHEN** the user adds a kit to an open setup and presses Undo
- **THEN** the kit's scenes and sources are gone and the setup is as before

### Requirement: Editable Kit Copy
The user SHALL be able to copy a kit's pages to a folder of their choice. The kit's sources
SHALL then use that folder and keep their field values.

#### Scenario: Customize the HTML
- **WHEN** the user copies the Frost kit's pages and edits the copied Starting Soon page
- **THEN** the scene shows the edited page, and other setups using Frost are unchanged
