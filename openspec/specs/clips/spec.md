# clips Specification

## Purpose

Saved clips: the sound they carry from the clip engine, playing their tracks in the Clips player,
and keeping those tracks when a clip is trimmed.

## Requirements

### Requirement: Clip Engine Audio
When clip mode buffers on its own engine, that engine SHALL mix the studio's microphone sources
with their device, filters, volume, mute and sync offset (the default microphone when the studio
has none), together with the game capture's sound and desktop audio.

#### Scenario: Noise suppression in clips
- **WHEN** the studio microphone has noise suppression and clip mode buffers on its own engine
- **THEN** the microphone in the clips is noise-suppressed as on the stream

### Requirement: Clip Player Tracks
The clip player SHALL offer the full mix and each further named audio track of the selected
clip or recording. Choosing source tracks SHALL play only those, mixed; choosing the full mix SHALL play
the first audio stream. The choice SHALL be usable from the keyboard and labelled for screen readers.

#### Scenario: Game without the mic
- **WHEN** the user opens a clip and selects only the "Game capture" track
- **THEN** the player plays the game's sound without the microphone

#### Scenario: Clip without source tracks
- **WHEN** the clip has a single audio stream
- **THEN** no track choice is shown

### Requirement: Trim Keeps Tracks
Trimming a clip (lossless or precise) SHALL keep every audio stream with its name and default
flag.

#### Scenario: Trimmed clip keeps the mic track
- **WHEN** a clip with Game capture and Microphone tracks is trimmed
- **THEN** the trimmed file has the same tracks with the same names

### Requirement: Recordings in the Clips View
The Clips view SHALL have a remembered Clips | Recordings switch; the Show filter SHALL filter only
within the chosen tab. The Recordings tab SHALL list the files saved directly in the recording
folder, newest first, with thumbnail, length and date, leaving out files still being recorded.
Missing details (length, thumbnail, marker events) SHALL be worked out in the background.

#### Scenario: Recordings are listed
- **WHEN** the user has two recordings and three clips and picks the Recordings tab
- **THEN** only the two recordings are shown, newest first, with their lengths

#### Scenario: All clips means clips
- **WHEN** the Clips tab is open with the Show filter on All
- **THEN** every clip is shown and no recording is

#### Scenario: Recording in progress
- **WHEN** a recording is running and the user opens the Recordings tab
- **THEN** the file being written is not listed until the recording stops

### Requirement: Recording Actions
The user SHALL be able to play, rename, favorite, reveal, copy, delete and trim a recording from
the Clips view, and save part of a recording as a new clip in the clip library. Deleting a
recording SHALL also delete its marker file.

#### Scenario: Cut a clip from a recording
- **WHEN** the user selects a recording, sets the trim to 1:00–1:20 and saves it as a new clip
- **THEN** a 20-second clip appears in the clip library with the recording's events from that span

### Requirement: Clip Tags
Clips and recordings SHALL carry any number of user tags, saved in their sidecar. The details
panel SHALL let the user add a tag (suggesting tags already used) and remove one. A Tag filter
SHALL show only the entries that have the chosen tag.

#### Scenario: Tag and filter
- **WHEN** the user tags two of five clips "funny" and picks "funny" in the Tag filter
- **THEN** only those two clips are shown

#### Scenario: Tags move with the file
- **WHEN** a tagged clip's folder is opened by Clutch on another PC
- **THEN** the clip shows the same tags

### Requirement: Clip Multi-Select
The Clips view SHALL let the user select several entries (Ctrl+click toggles one, Shift+click
selects a range, Ctrl+A selects all shown, Esc clears). With more than one selected, the details
panel SHALL offer Favorite, Unfavorite, Add tag, Remove tag, Make a montage (clips only) and
Delete, which asks for a second press and then removes every selected file with its sidecar and
thumbnail without freezing the studio.

#### Scenario: Delete several clips
- **WHEN** the user Ctrl+clicks three clips and presses Delete twice
- **THEN** the three clips and their sidecars and thumbnails are removed and the rest remain

#### Scenario: Montage from a selection
- **WHEN** the user selects four clips and picks Make a montage
- **THEN** a new montage opens with those four clips

### Requirement: Clip Library Views
The Clips view SHALL offer a Grid view (thumbnails) and a List view (a row per entry with a small
thumbnail, title, game, tags, length, date and size), and SHALL remember the choice. In the Grid
view, moving the pointer across a thumbnail SHALL show the entry at the matching point in time,
from small frames made in the background once per file and kept in Clutch's cache.

#### Scenario: Scrub preview
- **WHEN** the pointer moves from the left edge to the middle of a 20 s clip's thumbnail
- **THEN** the thumbnail shows a frame from about 10 s into the clip

#### Scenario: View remembered
- **WHEN** the user switches to List and restarts Clutch
- **THEN** the Clips view opens in List

### Requirement: Fullscreen Clip Playback
The Clips view SHALL show the selected clip or recording over the whole screen, from a button in
the player, the F key or a double-click on the picture, with play/pause, seeking, time and volume.
While playing, the controls and the pointer SHALL hide after a short time without pointer movement.
Leaving fullscreen SHALL restore the window as it was and keep the playback position.

#### Scenario: Watch a clip in fullscreen
- **WHEN** a clip is playing and the user presses F
- **THEN** the clip fills the screen and keeps playing from the same position

#### Scenario: Leave with Esc
- **WHEN** a clip is in fullscreen and the user presses Esc
- **THEN** the window returns to its earlier size and the Clips view is still open

#### Scenario: Delete key in fullscreen
- **WHEN** a clip is in fullscreen and the user presses Delete
- **THEN** nothing is deleted

### Requirement: Clip Details Stay Reachable
Audio tracks, tags and tag suggestions in the clip details SHALL wrap onto further lines when they
don't fit the pane, and the details SHALL scroll when they are taller than the window.

#### Scenario: Many audio tracks
- **WHEN** the selected clip has more audio tracks than fit on one line
- **THEN** the remaining tracks are shown on the next lines and can be chosen

#### Scenario: Before playing
- **WHEN** the user selects a clip that has not been played yet
- **THEN** its audio tracks and the current volume are shown

#### Scenario: Smallest window
- **WHEN** Clutch is at its smallest width and a clip is selected
- **THEN** the seek bar can still be dragged from the start to the end of the clip

### Requirement: Deleted Files Go to the Trash
Deleting clips, recordings or montages, and replacing one with its trimmed version, SHALL move the
file to the system's trash when the drive has one with room for it, and the message SHALL only say
it is there when it is. Clips removed automatically to stay under the size limit are not kept.

#### Scenario: Restore a deleted clip
- **WHEN** the user deletes a clip and restores its files from the Recycle Bin
- **THEN** the clip is back in the library with its title and tags

#### Scenario: Replace with a trim
- **WHEN** the user trims a clip with Replace
- **THEN** the original is in the Recycle Bin and the trimmed clip has its place

### Requirement: Clip Title Editing
A title being typed SHALL be saved to the clip it was typed for when the user presses Enter, leaves
the field, selects another clip or leaves the Clips view.

#### Scenario: Another clip is selected while typing
- **WHEN** the user types a new title for one clip and clicks another without pressing Enter
- **THEN** the first clip has the new title, the second keeps its own, and Space plays the second

### Requirement: Trim Controls Within Reach
The clip details SHALL show the trim controls directly under the player, and SHALL show a scroll
indicator when the details are taller than the pane.

#### Scenario: Clip with many tracks
- **WHEN** the user selects a clip with many audio tracks in a 1440 × 900 window
- **THEN** the trim controls are visible without scrolling

### Requirement: Trim Keys
In the Clips view and its fullscreen player, I SHALL set the trim start and O the trim end to the
playback position, except while a text field has the keyboard. The seek bar SHALL mark the kept part
when it is shorter than the clip.

#### Scenario: Trim with the keys
- **WHEN** the user presses I at 0:05 and O at 0:12
- **THEN** the trim runs from 0:05 to 0:12 and the seek bar marks that part

#### Scenario: Typing a title
- **WHEN** the user types a title containing "i" and "o"
- **THEN** the trim doesn't change

### Requirement: Clip Search
The Clips view's search SHALL match an entry when every word typed is found in its title, game, tags
or event names, ignoring case and word order. Ctrl+F SHALL move the keyboard to the search field.

#### Scenario: Words from different places
- **WHEN** the user searches "valorant ace" and a Valorant clip has an Ace event but neither word in its title
- **THEN** that clip is shown

### Requirement: Clip Sorting
The Clips view SHALL sort entries by Newest, Oldest, Longest, Shortest, Largest or Title A–Z, and
SHALL remember the choice separately for Clips and Recordings. Entries whose length isn't known yet
SHALL come last when sorting by length.

#### Scenario: Order remembered
- **WHEN** the user sorts clips by Longest, leaves recordings on Newest and restarts Clutch
- **THEN** clips are sorted longest first and recordings newest first

#### Scenario: Range in the shown order
- **WHEN** clips are sorted by Title and the user clicks the first and Shift+clicks the third
- **THEN** the first three clips as shown are selected

### Requirement: Clip Filter Feedback
While a search or filter is active, the Clips view SHALL show how many entries match out of all in
the tab, and SHALL offer to clear the search and filters. When entries exist but none match, it SHALL
say so instead of saying the library is empty.

#### Scenario: Nothing matches
- **WHEN** the library has 84 clips and the search matches none
- **THEN** the page says no clips match and "Clear filters" shows all 84 again

### Requirement: Stable Clip Filters
The game and tag filters SHALL keep the chosen game or tag when others appear or disappear, and
SHALL return to all when no entry has it any more.

#### Scenario: New game while filtering
- **WHEN** the user filters by "Valorant" and a clip from "Apex Legends" is saved
- **THEN** the filter still shows Valorant clips

### Requirement: Hidden Selection Closes
When a search or filter hides the selected entry, the Clips view SHALL save a title being typed for
it, stop its playback and close its details.

#### Scenario: Searching while a clip plays
- **WHEN** a clip is playing and the user types a search that doesn't match it
- **THEN** playback stops and the details pane closes
