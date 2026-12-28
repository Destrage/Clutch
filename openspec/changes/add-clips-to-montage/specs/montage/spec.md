## ADDED Requirements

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
