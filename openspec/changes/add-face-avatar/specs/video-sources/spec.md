## ADDED Requirements
### Requirement: Camera Avatar
The camera source SHALL offer an Avatar setting with the choices Off (the default), Avatar only and
Mask on my face. Avatar only SHALL show only a 3D character on a transparent background. Mask on my
face SHALL show the camera picture with the character's head over the streamer's head. A camera saved
by an earlier version SHALL load with the setting off.

#### Scenario: Avatar only
- **WHEN** the user sets Avatar to Avatar only
- **THEN** the source shows the character on a transparent background and no part of the camera picture

#### Scenario: Mask
- **WHEN** the user sets Avatar to Mask on my face and moves around in view
- **THEN** the character's head stays over the user's head in every frame shown

#### Scenario: Existing camera
- **WHEN** a scene collection saved before this change is opened
- **THEN** its cameras look the same as before

### Requirement: Character Follows the Face
The character SHALL follow the streamer's head position, turn and tilt, SHALL blink with them, and
SHALL open and close its mouth with theirs. Characters with a mouth, eyebrows or irises SHALL also follow
smiles and pursed lips, each eyebrow raised or lowered, and where the eyes look. A head that keeps still SHALL look still, also in dim light. Tracking SHALL run on the PC without sending camera pictures
anywhere, and SHALL NOT block rendering.

#### Scenario: Talking and turning
- **WHEN** the user turns their head to the left while talking
- **THEN** the character turns the same way and its mouth moves

#### Scenario: One eyebrow
- **WHEN** the user raises one eyebrow and the character has eyebrows
- **THEN** that eyebrow of the character rises and the other stays

#### Scenario: Slow PC
- **WHEN** tracking takes longer than a camera frame
- **THEN** the character updates less often and the canvas keeps its frame rate

### Requirement: Face Never Shown by Accident
While Avatar is on, the camera source SHALL NOT output a camera picture in which the
streamer's face has not been found and covered. This SHALL hold for the preview, streams,
recordings, clips and the virtual camera. When no covered picture is available, the source SHALL
show the character without the camera picture.

#### Scenario: Tracker still loading
- **WHEN** Clutch starts with a Mask on my face camera in the live scene
- **THEN** the character on a plain card is shown until the first covered picture is ready

#### Scenario: Face lost
- **WHEN** the tracker can't find the face for more than half a second in Mask on my face
- **THEN** the source shows the character on a plain card until the face is found again

#### Scenario: Tracker fails
- **WHEN** the face model can't be loaded
- **THEN** the character on a plain card is shown and the source's status says that tracking isn't working

### Requirement: Avatar Warnings
The studio SHALL ask before turning Avatar off while streaming or recording. It SHALL warn
when another source shows the same camera without an avatar. The Mask on my face choice SHALL say that other
people, the body and the room stay visible.

#### Scenario: Turning it off while live
- **WHEN** the user sets Avatar to Off while streaming
- **THEN** the studio asks first, and the avatar stays on unless the user confirms

#### Scenario: Same camera twice
- **WHEN** a camera with Avatar on is also used by another camera source with it off
- **THEN** the studio warns and names that source

### Requirement: Built-in Characters
Clutch SHALL include original characters to choose from, in a Cartoon, a Realistic and an
Anime style, with an adjustable main color and size. No character SHALL show any part of the streamer's real face.

#### Scenario: Changing character
- **WHEN** the user picks another character while Avatar is on
- **THEN** the character changes without the camera picture being shown uncovered

### Requirement: Create a Character
Clutch SHALL let the user build a character from built-in parts and colors with a live preview, and
save, rename and delete it. Saved characters SHALL appear next to the built-in ones.

#### Scenario: Saving a character
- **WHEN** the user picks a head, eyes, a mouth and headwear and saves it as "Boss"
- **THEN** "Boss" can be chosen as the Character of any camera, also after a restart

#### Scenario: Character that isn't there
- **WHEN** a camera uses a saved character that was deleted or is on another PC
- **THEN** the face stays covered by a built-in character, and the setting says that the chosen one isn't on this PC

### Requirement: Import a Character
Clutch SHALL import VRM and GLB files as characters, SHALL show the author and license stored in a VRM
file before saving, and SHALL reject files it can't use with a reason. In Mask on my face, an imported
character SHALL cover the face even when the model has holes or is smaller than the face.

#### Scenario: VRM avatar
- **WHEN** the user imports a VRM avatar with blink and mouth shapes
- **THEN** it follows the user's head, blinks and opens its mouth with them

#### Scenario: Model without face shapes
- **WHEN** the user imports a GLB model without face shapes
- **THEN** it follows the user's head, and Clutch says that its face won't move

#### Scenario: Broken file
- **WHEN** the user imports a damaged or oversized file
- **THEN** Clutch says why it can't be used, and the current character stays

#### Scenario: Model with holes
- **WHEN** an imported mask has open eye holes
- **THEN** a solid head shape is seen through them, not the user's face
