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
