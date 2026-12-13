# Change: Sound that fades with the scene change

## Why
When the program changes scene, the sounds of the scene being left stop the moment the transition
ends, and the new scene's sounds start at full level. Music is where this is heard most: going from
Starting Soon to Live cuts the music off mid-bar, and going to Be Right Back starts the BRB music at
full volume. A sound that is in both scenes already carries on; everything else jumps.

## What Changes
- **Fade the sound (an option on the transition):** next to the transition's kind and duration, a
  **Fade the sound** switch with a length (**Same as the transition** or a time in ms). Off in
  collections saved before this change, so nothing changes until it is turned on.
- **Only what changes fades:**
  - a source heard in both scenes keeps playing at its level, without a dip;
  - a source only in the scene being left fades out to silence;
  - a source only in the new scene fades in from silence;
  - global sources (microphone, desktop audio, soundboard, the stinger's own sound) are never faded.
- **Follows the transition:** with Fade, Slide and the other transitions the two fades overlap over
  the length; with a stinger, the old scene fades out up to the transition point and the new one
  fades in after it, under the stinger's own sound; with Cut the picture still changes at once and
  the sound of the old scene fades out over the length (500 ms when the length is "Same as the
  transition"), heard but no longer seen.
- **Even level:** the fades use an equal-power curve, so a crossfade of two songs doesn't dip in
  the middle.
- **Never unmutes or changes volume:** the fade is a level on top of each source's own volume and
  mute. A muted source stays silent through a fade, and the source's volume and mute settings are
  never changed by it.
- **A second scene change during a fade** starts from the level each source is at, so nothing
  jumps.
- **Per canvas:** a source shown on two canvases fades only in the mix of the canvas that changed
  scene.

## Impact
- Affected specs: transitions.
- Affected code: `estream-project` (`Transition` gains `sound`), `estream-engine` (`graph.rs`
  audio graph keeps the old scene's sources until their fade ends; per-canvas fade levels on the
  audio nodes), `estream-audio` mixer (per-node gain ramp on the real-time thread, no allocation),
  the transition settings UI (`ui/`), and the MCP/remote `set_transition` (the new field).
- Settings format: `Transition.sound` is optional; older collections load with it off.
