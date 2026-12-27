## ADDED Requirements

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
