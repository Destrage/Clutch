## ADDED Requirements

### Requirement: YouTube thumbnail
The Go live window and offline Stream details SHALL let the user choose a thumbnail for the YouTube
broadcast, from an image file or from a snapshot of the canvas the YouTube destination streams. The
thumbnail SHALL be saved with the setup's named stream details, in Clutch's own copy of the image.

#### Scenario: Image chosen for a setup
- **WHEN** the user picks an image on the YouTube card in the Apex setup and goes live
- **THEN** the next Go live in the Apex setup starts with the same image

#### Scenario: Snapshot of the canvas
- **WHEN** the user clicks Use the canvas now on a YouTube card whose destination streams a 9:16 canvas
- **THEN** a 720×1280 JPEG of the canvas's current picture becomes the thumbnail

### Requirement: Sending the YouTube thumbnail
The system SHALL upload the chosen thumbnail to the broadcast after it is created or updated, and
again when the details are saved while live. A refused thumbnail SHALL NOT stop the stream from
going live; the result SHALL say why it was refused and how to fix it.

#### Scenario: Thumbnail on the broadcast
- **WHEN** the user goes live with a thumbnail chosen
- **THEN** the YouTube broadcast shows that image as its thumbnail

#### Scenario: Channel can't use custom thumbnails
- **WHEN** YouTube refuses the thumbnail because the channel isn't verified
- **THEN** the stream still goes live and the message says to turn on intermediate features in YouTube Studio

#### Scenario: Large image
- **WHEN** the chosen image is over 2 MB or isn't JPEG or PNG
- **THEN** Clutch saves a JPEG copy under 2 MB and uses that
