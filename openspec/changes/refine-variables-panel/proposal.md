# Change: The Studio Variables panel lists the selected scene's variables

## Why
With more variables (and the Channel group from `add-channel-variables`), the Studio Variables
panel lists everything the setup has, so the few the scene on screen uses are hard to find while
setting it up or streaming.

## What Changes
- The Studio Variables panel has a **This scene / All** switch, on This scene by default.
- **This scene** lists the variables the selected scene uses: settings of its sources (in groups
  too) bound to a variable, and `{placeholders}` in its text sources' text, built-in and Channel
  names included. Edits waiting for Apply, and variables added or renamed in the panel, stay in
  view.
- With nothing used, the panel says so and how many All would show.
- The Automation page's Variables tab keeps listing every variable.

## Impact
- Affected specs: variables.
- Affected code: `apps/estream/src/variables_ui.rs` (`used_in_scene`), `apps/estream/src/app.rs`
  (`sync_variables`, `var_act` "scope"), `apps/estream/ui/variables.slint`, `ui/app.slint`.
- UI only; no file format changes. The switch isn't saved between runs.
