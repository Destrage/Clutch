## ADDED Requirements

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
