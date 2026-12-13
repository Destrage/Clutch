## ADDED Requirements

### Requirement: Sound Fades With the Scene Change
The transition SHALL have a "Fade the sound" option with a length (the transition's duration, or a
time in ms). When it is on and the program changes scene on a canvas, sources heard only in the
scene being left SHALL fade out to silence and sources heard only in the new scene SHALL fade in
from silence, with an equal-power curve. Sources heard in both scenes, and global sources, SHALL
play on at their level. The option SHALL be off in collections saved without it.

#### Scenario: Music that is only in the old scene
- **WHEN** "Fade the sound" is on with a 1 s Fade and the program changes from a scene with music
  to one without it
- **THEN** the music is at about -3 dB of its level half-way through and silent at 1 s

#### Scenario: The same source in both scenes
- **WHEN** both scenes show the same music source
- **THEN** its level is unchanged during the whole transition

#### Scenario: Microphone
- **WHEN** a scene change fades the sound
- **THEN** the global microphone and desktop audio are not faded

#### Scenario: Option off
- **WHEN** an older collection is opened
- **THEN** "Fade the sound" is off and scene changes sound as they did before

### Requirement: Sound Fades for Cut and Stinger Transitions
With "Fade the sound" on, a Cut SHALL still change the picture at once while the old scene's
sources fade out over the length (500 ms when it follows the transition), heard but not seen. A
stinger SHALL fade the old scene's sources out up to its transition point and fade the new scene's
in after it, under the stinger's own sound, which is never faded.

#### Scenario: Cut
- **WHEN** a Cut changes the scene with "Fade the sound" on and the length following the transition
- **THEN** the next frame shows the new scene and the old scene's music fades out over 500 ms

#### Scenario: Stinger
- **WHEN** a stinger with a 440 ms transition point runs with "Fade the sound" on
- **THEN** the old scene's music is silent by 440 ms and the new scene's music rises after it

### Requirement: Sound Fades Leave Volume and Mute Alone
A sound fade SHALL be a level applied on top of each source's own volume and mute: a muted source
SHALL stay silent through a fade, and a fade SHALL never change any source's saved volume or mute.
A scene change during a fade SHALL start each source from the level it is at. A source shown on
two canvases SHALL fade only in the mix of the canvas that changed scene.

#### Scenario: A muted source stays muted
- **WHEN** a scene change fades the sound while a scene source is muted
- **THEN** that source is silent before, during and after the fade, and is still muted afterwards

#### Scenario: Quick second change
- **WHEN** the program changes scene again half-way through a fade
- **THEN** each source's level continues from where it was, without a jump
