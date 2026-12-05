# Change: Conditions in macros (If … Otherwise)

## Why
Stream variables let one change reach every source that uses it, but some changes depend on
others. When tonight's game is Apex, the accent should be red, the logo the Apex one and the
title "Apex ranked". For PUBG they should be different values. Today that takes one macro per game,
started by hand. A macro can't look at a value and choose what to do.

## What Changes
- **An If step.** A macro step that checks one condition and runs its **Then** steps when it
  holds, or its **Otherwise** steps (optional) when it doesn't. Steps in either branch can be
  any step, including another If, so "else if" is an If inside Otherwise.
- **Conditions:**
  - A variable compared with a value: is, is not, contains, is empty, is not empty,
    more than and less than (numbers), is on and is off (on/off variables). A countdown can be
    checked for running or not running.
  - A scene is on program (on its canvas).
  - An output is running: stream, recording, replay buffer or virtual camera.
- **The macro editor** shows an If as a block: the condition on its first row, its Then
  steps indented under it, an Otherwise row, and its Otherwise steps indented under that. Steps
  can be added to either branch and moved in and out of it.
- **Example the feature is for.** One macro, "When `game` changes", with steps:
  "If `game` is Apex: set `accent` to red, `logo` to apex.png, switch to Apex Live.
  Otherwise if `game` is PUBG: …". Hotkeys and the Variables panel then only need to change
  `game`.
- **API and MCP.** Macros with If steps can be read and run like others. The step's JSON is
  part of the macro file format.

## Not in this change
- Several conditions joined by and/or (nest Ifs instead). This could be added later if it's
  missed.
- Loops, and steps that wait for a condition.
- A planning tab under Chat that lists scenes and their macros. That would be its own change,
  and builds on this one.

## Impact
- Affected specs: automation.
- Affected code: `estream-project` (automation model), `estream-automation` (runner),
  `apps/estream` (macro editor UI).
- Depends on add-clutch-pages (stream variables and the Variable changes trigger).
- Old macro files load unchanged.
- Opening a setup in an older Clutch: today a step type it doesn't know fails the whole
  macro list. This change also makes a macro with an unknown step load switched off, with the
  step kept as it was, so later versions can add steps safely. Versions released before this
  change still can't read a setup that has If steps.
