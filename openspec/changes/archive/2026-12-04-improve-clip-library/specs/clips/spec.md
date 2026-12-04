## MODIFIED Requirements

### Requirement: Recordings in the Clips View
The Clips view SHALL have a Clips | Recordings switch at the top that picks the library shown.
The Recordings tab SHALL list the video files saved directly in the recording folder, newest
first, with thumbnail, length and date, leaving out any file still being recorded. Recordings
without details SHALL get their length, a thumbnail and the events from their marker file in the
background, saved next to the recording. The Show filter SHALL only filter within the chosen tab,
and the last tab SHALL be remembered.

#### Scenario: Recordings are listed
- **WHEN** the user has two recordings and three clips and picks the Recordings tab
- **THEN** only the two recordings are shown, newest first, with their lengths

#### Scenario: All clips means clips
- **WHEN** the Clips tab is open with the Show filter on All
- **THEN** every clip is shown and no recording is

#### Scenario: Recording in progress
- **WHEN** a recording is running and the user opens the Recordings tab
- **THEN** the file being written is not listed until the recording stops

## ADDED Requirements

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
