# Change: Variable suggestions while typing

## Why
Text sources show variables through placeholders such as `{latest.follower}` or
`{countdown:start}`, but the names have to be typed from memory. Clutch now has more than thirty
names (the setup's own variables, the built-ins and the Channel group from
`add-channel-variables`), and a misspelled one stays on screen exactly as typed, which usually gets
noticed only after it has gone out on the stream.

The macro editor already has a search picker (`NameField`) for variables, but it lists only the
setup's own variables. If conditions can already read the Channel and built-in values, so
`followers.twitch` works there, but only if it's typed exactly.

## What Changes
- **Suggestions in text:** in a text source's text field (single-line and multi-line), typing `{`
  opens a list of the names a placeholder can use: the setup's and shared variables (countdowns
  among them), the built-ins (`uptime`, `time`, `title`, `category`) and the Channel
  variables.
  - Typing more narrows the list: exact matches first, then names that start with the text, then
    names that contain it (the existing `Matching` rules).
  - Each row shows the name, its group (Setup, Shared, Built-in, Channel) and its current value,
    so `subscribers.youtube  1170` shows what will appear before it's picked.
  - Up and Down move through the list. Enter, Tab or a click inserts the name and its closing `}`
    and puts the cursor after it. Escape, or moving the cursor out of the placeholder, closes
    the list (names may hold spaces, so a space doesn't).
  - `{{` (a literal brace) opens nothing.
- **Unknown names pointed out:** under the field, a short line lists placeholders that match no
  name ("No variable named `{folowers.twitch}`"), so a typo is caught before it reaches the stream.
- **Macro picker lists everything readable:** the variable picker in If conditions lists the
  Channel and built-in variables (it already does). Set variable and Next option keep listing
  only the variables they can change.

## Impact
- Affected specs: automation (variables).
- Affected code: `apps/estream/ui` (`widgets.slint` suggestion list for `TextField`/`TextArea`,
  `inspector.slint` text properties, `automation.slint` condition picker), `apps/estream/src`
  (`app.rs` names, groups and values for the list; `variables_ui.rs`), `crates/estream-project`
  (`variables::BUILT_IN` and `CHANNEL` are the name sources).
- UI thread only: values come from what the UI already holds (snapshot variables and the channel
  map), with no new polling and nothing on the real-time threads. Inserting a name is an ordinary
  text edit and goes through the existing property edit command, so it's a single undo step.
- No file format changes.
