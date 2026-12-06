# Change: An Automation page for macros and variables

## Why
Macros and variables are edited in two cramped places. The macro editor is a dialog 920px
wide, so with If blocks, nested steps and two rows of trigger buttons, rows run out of
room. Variables live in a studio dock that shares space with the preview. Setting up "when
the game changes, set these five things" means going back and forth between the two.
Clips, Montages and Chat are already full pages in the sidebar. Macros and variables
should be one too.

## What Changes
- **An Automation page in the sidebar**, after Montages and Chat, with the same full-window
  layout as Clips and Montages. It has two tabs:
  - **Macros:** the macro list on the left, and the editor using the rest of the width. The
    editor is the one from the dialog, with the same triggers, steps and If blocks, laid out
    for the wider space: trigger and step buttons sit in one "Add" menu each instead of rows
    of buttons.
  - **Variables:** every variable with its editor, as in the dock, plus room for what the dock
    hides behind a popup: name, type, options of a choice, sharing.
- **Simpler to start.** An empty page offers the common starting points ("Switch scene on a
  hotkey", "Set variables when the game changes") that fill in a macro to edit.
- **The studio keeps a quick Variables dock** for changing values while live (edit, Apply,
  Revert, start and stop countdowns). Creating, renaming and retyping variables move to the
  page. The dock's settings button opens the page.
- **The Automation dialog goes away.** Everything that opened it (the menu, the command
  palette, "Edit macro" links) opens the page instead.

## Not in this change
- The scene-planning view (a run sheet of scenes and the macros and keys that drive them).
  It would be a third tab here later and is its own change.
- Cycling a variable to its next option (add-variable-cycle).

## Impact
- Affected specs: studio-ui (Sections), automation.
- Affected code: `apps/estream` UI only: a new page component, the sidebar, the editor
  moved out of `automation.slint`'s dialog, the Variables dock trimmed. No change to the macro
  or variable model or files.
- Depends on add-macro-conditions (the editor it moves).
