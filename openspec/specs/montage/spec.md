# montage Specification

## Purpose

How a montage is framed and bookended: the intro and outro clips that open and close it, how
clips of another shape fit its frame, and the size and frame rate it is made at. Building and
editing montages from clips is in the clips spec.

## Requirements

### Requirement: Intro and Outro Clips
The system SHALL let the user choose a default intro clip and outro clip, kept for later
montages.
A new montage SHALL start with the intro first and the outro last on the timeline. The user
SHALL be able to turn off or replace either one per montage. Editing, reordering and
the automatic montage SHALL change only the content between them, and the intro and outro SHALL stay at
the ends. Each SHALL have its own transition into or out of the content.

#### Scenario: New short with intro and outro
- **WHEN** the user has an intro and an outro set and creates a montage from three clips
- **THEN** the timeline is intro, the three clips, outro, and the export plays them in that order with audio in sync

#### Scenario: Automatic montage with music
- **WHEN** the user creates a montage with music while an intro and an outro are set
- **THEN** the intro and outro play whole at the ends, the cuts in between land on beats, and an opening title starts after the intro

#### Scenario: Turned off for one montage
- **WHEN** the user turns off the outro in one montage
- **THEN** that montage ends with its content, and other montages still get the outro

#### Scenario: Missing intro file
- **WHEN** the intro file was moved or deleted
- **THEN** the montage opens, the intro shows as missing, and the user can pick another or turn it off

### Requirement: Montage Framing
When a clip's shape differs from the montage's, the system SHALL frame it as Frosted (whole
picture over a blurred copy of itself), Zoom to fill, Fit (plain bars) or Custom (user placed),
set per montage with a per-segment override. Frosted SHALL be the default for new montages,
older montages SHALL keep their zoomed crop, and the preview SHALL match the export.

#### Scenario: Landscape clip in a vertical short
- **WHEN** a 16:9 clip is in a 9:16 montage with Frosted framing
- **THEN** the picture fills the width in the middle and a blurred copy fills the top and bottom, with no black bars

#### Scenario: Zoom to fill
- **WHEN** the user picks Zoom to fill and slides the position to the left
- **THEN** the frame is filled with the left part of the picture

#### Scenario: Custom placement
- **WHEN** the user drags a segment's picture in the preview and resizes it with the mouse wheel
- **THEN** the export places it at the same spot and size, with the frosted background behind it

### Requirement: Montage Resolution
The system SHALL let the user choose the montage's shape (Horizontal 16:9, Vertical 9:16,
Square), size (720p, 1080p, 1440p, 2160p) and frame rate (30 or 60). Export SHALL use them by
default.
Changing the shape SHALL keep each segment's framing choice and reframe it for the new shape.

#### Scenario: Vertical 1080p export
- **WHEN** the user picks Vertical 9:16 at 1080p, 60 fps and exports
- **THEN** the file is 1080×1920 at 60 fps

#### Scenario: Switch shape
- **WHEN** the user switches a Frosted montage from Horizontal to Vertical
- **THEN** every segment is reframed for 9:16 with its framing choice kept

### Requirement: Short Templates
The system SHALL keep a list of named short templates. Each template SHALL hold a shape, size,
frame rate, framing, optional intro and outro clips, an end fade, a title pattern, a
description, tags and a YouTube privacy. The user SHALL be able to create, rename, edit and
delete templates and choose a default.

#### Scenario: Older settings
- **WHEN** settings saved by an earlier version are loaded
- **THEN** they load with no short templates and nothing else changes

#### Scenario: Editing a template
- **WHEN** the user changes a template's outro and saves it
- **THEN** shorts made from that template afterwards end with the new outro

### Requirement: First Short Template
When no short templates exist and the user opens Make a short, the system SHALL create one from
the saved montage intro and outro, in 9:16, 1080p, 60 fps, Frosted, unlisted.

#### Scenario: A first template from the montage defaults
- **WHEN** a user with a saved montage intro and outro and no short templates opens Make a short
- **THEN** a template with that intro and outro, 9:16 1080p60, Frosted and unlisted is chosen

### Requirement: Short Title Pattern
A template's title pattern SHALL fill `{title}`, `{game}` and `{date}` from the clip.

#### Scenario: Title pattern
- **WHEN** the title pattern is `{title} #shorts` and the clip is titled "Clutch ace"
- **THEN** the short's title starts as "Clutch ace #shorts"

### Requirement: Make a Short From a Clip
The Clips view SHALL offer Make a short for a selected clip or recording. It SHALL open a short
panel with a template picker, the part of the clip to use (starting from its trim range), a
preview, and the title, description and tags from the template, editable for this short.

#### Scenario: Changing the template
- **WHEN** the user picks another template in the short panel
- **THEN** the preview and the format, framing, intro and outro follow the new template, and
  text the user typed for this short is kept

### Requirement: Short Is a Montage
A short SHALL be a montage with the chosen part of the clip as its only content, between the
template's intro and outro, in the template's format and framing. It SHALL be saved with the
montages and SHALL open in the montage editor on request.

#### Scenario: A short from a trimmed clip
- **WHEN** the user trims a clip to 12 s–40 s and makes a short with a template that has an
  intro and an outro
- **THEN** the short is the intro, the clip from 12 s to 40 s framed by the template, then the
  outro, in the template's size

#### Scenario: More editing
- **WHEN** the user presses Open in editor in the short panel
- **THEN** the short opens in the montage editor

### Requirement: Save a Short
The short panel SHALL offer Save, which exports the short to the montage folder and shows the
file in the file manager.

#### Scenario: Save
- **WHEN** the user presses Save
- **THEN** the short is exported and its file is shown selected in the file manager

### Requirement: Upload a Short to YouTube
The short panel SHALL offer YouTube, which exports the short and uploads it to the signed-in
channel with its title, description, tags and privacy. Progress SHALL show in the panel, the
upload SHALL be cancellable, and the video's link SHALL show when it is done.

#### Scenario: Upload to YouTube
- **WHEN** the user, signed in to YouTube, presses YouTube with privacy Unlisted
- **THEN** the short is uploaded as unlisted with its title, description and tags, and the
  panel shows its link with Open and Copy

#### Scenario: Not signed in
- **WHEN** the user presses YouTube without a YouTube account connected
- **THEN** the panel offers to connect YouTube and nothing is uploaded

### Requirement: YouTube Upload Failures
When a YouTube upload fails (quota used up, signed out, network), the system SHALL keep the
exported file, say why in plain words, and offer the YouTube Studio upload page.

#### Scenario: Quota used up
- **WHEN** the upload is refused because the API quota is used up
- **THEN** the panel says today's YouTube uploads from Clutch are used up, shows the saved file
  and offers the YouTube Studio upload page

### Requirement: Share a Short on Other Platforms
The short panel SHALL offer TikTok, Instagram and Facebook. Each SHALL export the short, show
the file in the file manager, copy the title and tags to the clipboard, and open that
platform's upload page in the browser.

#### Scenario: TikTok
- **WHEN** the user presses TikTok
- **THEN** the short is exported and shown in the file manager, its title and tags are on the
  clipboard, and TikTok's upload page opens in the browser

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

### Requirement: Finding Clips for a Montage
When the user picks clips for a new montage, the system SHALL offer the search, game, tag and kind
filters and sort orders of the Clips view, with the same matching rules. While a search or filter is
on, it SHALL show how many clips match and offer to clear them, and SHALL say so when none match.
The order SHALL start as the one used in the Clips view, and changing it SHALL NOT change that one.

#### Scenario: Search while picking
- **WHEN** the user starts a new montage and searches "valorant ace"
- **THEN** only clips where both words match a title, game, tag or event are listed

#### Scenario: Nothing matches
- **WHEN** the library has clips and none match the search
- **THEN** the page says no clips match, and clearing the filters lists them all again

### Requirement: Picks Outlast Filters
A picked clip SHALL stay picked when a search, filter or sort order hides or moves it. The system
SHALL show the number of picks and their total length, and SHALL offer to list only the picked clips.
A wizard opened with clips from the Clips view SHALL start by listing only those.

#### Scenario: Gathering over two searches
- **WHEN** the user picks two clips, searches for something else and picks a third
- **THEN** three clips are picked and all three go into the montage

#### Scenario: Opened from a selection
- **WHEN** the user selects five clips in the Clips view and makes a montage from them
- **THEN** the wizard lists those five as picked, and the whole library is one click away

### Requirement: Picking Several Clips
The system SHALL let the user pick a range of clips in the order shown, pick every clip shown, and
clear all picks. Picking every clip shown SHALL keep earlier picks.

#### Scenario: Pick all shown
- **WHEN** one clip is picked and the user filters by a tag that three other clips have and picks all
  shown
- **THEN** four clips are picked

### Requirement: Current Montage Choices
While the user picks clips, the list SHALL follow the library: new clips SHALL appear, and deleted
ones SHALL leave the list and the picks. A recording in progress SHALL NOT be offered for highlights.

#### Scenario: Clip deleted while picking
- **WHEN** a picked clip is deleted while the wizard is open
- **THEN** it is no longer listed or counted

#### Scenario: Recording in progress
- **WHEN** the user opens the highlights list while recording
- **THEN** the unfinished file isn't listed

### Requirement: Adding Clips to a Montage
The montage editor SHALL let the user add clips from the library and highlights from recordings to
the open montage, picked in the same way as for a new montage. Clips already in the montage SHALL be
marked and SHALL still be addable. Leaving without adding SHALL NOT change the montage.

#### Scenario: A forgotten clip
- **WHEN** the user opens a finished montage, presses Add clips and picks one clip
- **THEN** the clip is in the montage, and every other clip keeps its trim, speed, framing and
  transitions

#### Scenario: Changing one's mind
- **WHEN** the user picks two clips and presses Back
- **THEN** the editor shows the montage as it was

### Requirement: Place of Added Clips
Added clips SHALL go after the selected clip or, when none is selected or the user chooses so, at the
end. They SHALL stay between the intro and the outro, in the order they were recorded, each whole and
joined with cuts. With the intro selected they SHALL go right after
it; with the outro selected they SHALL go at the end, before it.

#### Scenario: At the end of a montage with an outro
- **WHEN** no clip is selected and the user adds three clips to a montage with an outro
- **THEN** the three clips play after the last clip and before the outro, oldest first

#### Scenario: After the selected clip
- **WHEN** the second of four clips is selected and the user adds one clip
- **THEN** the new clip is third, selected, with the playhead at its start

#### Scenario: With the intro selected
- **WHEN** the intro is selected and the user adds one clip
- **THEN** the clip plays right after the intro, before every other clip

### Requirement: Undoing Added Clips
Adding several clips at once SHALL be one undo step.

#### Scenario: Undo
- **WHEN** the user adds five clips and presses Ctrl+Z
- **THEN** all five are gone and the montage is as it was before

### Requirement: Unreadable Added Clips
When the file of a picked clip can't be read, the system SHALL add the others and say which one was
left out.

#### Scenario: One broken file
- **WHEN** the user adds three clips and one file can't be read
- **THEN** two clips are added and a message names the third
