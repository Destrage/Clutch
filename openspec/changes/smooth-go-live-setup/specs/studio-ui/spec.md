## ADDED Requirements

### Requirement: Clipping on sound knobs
A sound knob SHALL show a red mark when its source has peaked at 0 dB since the mark was last
cleared, the same state as the mixer's CLIP marker. Its hint SHALL say the sound is too loud and
how to fix it. Clicking the mark SHALL clear it in both places.

#### Scenario: Loud microphone
- **WHEN** the microphone peaks at 0 dB
- **THEN** its knob shows the red mark, and hovering says "Too loud: viewers hear distortion.
  Drag it down, or add a Limiter."

#### Scenario: Clearing the mark
- **WHEN** the user clicks the red mark on a knob
- **THEN** the mark goes away on the knob and in the mixer
