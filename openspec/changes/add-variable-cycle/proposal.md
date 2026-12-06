# Change: Cycle a variable with a hotkey

## Why
With If blocks, one macro can set everything for a game when `game` changes. Changing `game`
still means opening the Variables dock, picking a value and pressing Apply. Mid-stream, a
single hotkey that steps `game` to its next option (Apex, then PUBG, then Valorant, then
Apex again) would be quicker, and the macros watching `game` do the rest.

## What Changes
- **A "Next option" step** for macros. It moves a variable one step on and sets it at once,
  like Set variable:
  - **Choice:** the next option in the variable's list, back to the first after the last.
  - **On/off:** flips it.
  - Other types can't be cycled. The step says so ("“title” is text: only choices and on/off
    variables can be cycled"), and the macro carries on with its next step.
- **Direction.** The step can go to the next or the previous option, so two hotkeys can step
  forward and back.
- **The usual setup:** a macro with a Hotkey trigger and one "Next option `game`" step. The
  "Variable changes" macros on `game` then run as they would after Apply.
- **API and MCP.** The step is part of the macro file format like other steps.

## Not in this change
- Cycling through a list of scenes, or one step per press. Both can be built from this step
  and an If block.
- Numbers going up or down by an amount.

## Impact
- Affected specs: automation.
- Affected code: `estream-project` (a new step), `estream-automation` (running it),
  `apps/estream` (the step in the macro editor, with the variable picker).
- Clutch versions with add-macro-conditions load a macro with this step but don't run it.
  Older versions can't read the setup.
- Depends on add-macro-conditions.
