## ADDED Requirements

### Requirement: Short Overlay
A short template SHALL hold an optional overlay: a transparent page drawn over the video and
under any titles, with values for the page's inputs. It SHALL show over the clip only (the
default) or over the whole short. Templates and montages saved without one SHALL load with none.

#### Scenario: A logo over the clip
- **WHEN** a template has the Corner logo overlay over the clip only, an intro and an outro
- **THEN** a short made from it shows the logo during the clip and not during the intro or outro

#### Scenario: Older settings
- **WHEN** short templates saved by an earlier version are loaded
- **THEN** they have no overlay and their shorts look as before

### Requirement: Shipped Short Overlays
The system SHALL ship the overlays Corner logo, Logo reveal, Name bar and Frame, each laid out
for 9:16, 1:1 and 16:9. Each SHALL offer the animation choices None, At the start and Repeat.

#### Scenario: No animation
- **WHEN** the user sets an overlay's animation to None
- **THEN** the overlay is still for as long as it shows

#### Scenario: No logo chosen
- **WHEN** an overlay's logo is empty
- **THEN** the rest of the overlay shows without a gap or a broken image

### Requirement: Short Overlay Settings
The template editor SHALL show the inputs listed in the overlay page's `clutch.json` as fields.
When an overlay is first turned on, logo, channel name and accent SHALL start from the open
setup's `logo`, `channel` and `accent` variables. Text values SHALL fill `{title}`, `{game}` and
`{date}` from the clip.

#### Scenario: Starting values
- **WHEN** the open setup has a `logo` variable and the user turns on Corner logo
- **THEN** the overlay's logo is that image

#### Scenario: Saved shorts keep their values
- **WHEN** the setup's `logo` variable changes after a short was saved
- **THEN** the saved short keeps the logo it was made with

### Requirement: Own Overlay Page
The user SHALL be able to choose an HTML file as the overlay, and to copy a shipped overlay to a
folder and use the copy.

#### Scenario: Customizing a shipped overlay
- **WHEN** the user presses Customize on Name bar and picks a folder
- **THEN** the page's files are copied there and the template uses the copy with the same values

### Requirement: Overlay Follows the Short's Time
An overlay's animation SHALL follow the short's time, not the clock on the wall. Every exported
frame SHALL show the overlay at that frame's time.

#### Scenario: A slow export
- **WHEN** a short with an animated overlay takes longer to export than to play
- **THEN** the animation in the file has its normal speed and no missing or repeated steps

#### Scenario: Seeking the preview
- **WHEN** the user moves the preview to one second into Logo reveal
- **THEN** the preview shows the logo as it is one second into the animation

### Requirement: Overlay Failures
When an overlay page is missing, fails to load or stops answering, the export SHALL stop, say why
in plain words and offer to export without the overlay.

#### Scenario: The page was deleted
- **WHEN** the user exports a short whose overlay page no longer exists
- **THEN** no file is written, the panel says the page is missing and offers Export without
  overlay

### Requirement: Overlay in the Montage Editor
A short opened in the montage editor SHALL keep its overlay, and the editor SHALL offer to remove
it.

#### Scenario: More editing
- **WHEN** the user opens a short with an overlay in the montage editor
- **THEN** the overlay shows in the editor's preview and in its export

### Requirement: Exports Give Way to a Live Stream
While a stream or a recording is running, montage and short exports SHALL slow down so the stream
keeps the resources it needs, and the short panel SHALL say that the export is slower.

#### Scenario: Exporting while live
- **WHEN** the user saves a short while streaming
- **THEN** the export runs at 20 frames a second or slower, the panel says it is slower while live,
  and the file is the same as one exported when not live
