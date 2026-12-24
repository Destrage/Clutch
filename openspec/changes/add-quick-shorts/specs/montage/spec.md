## ADDED Requirements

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
