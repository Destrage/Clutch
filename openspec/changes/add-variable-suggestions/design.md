# Design: Variable suggestions while typing

## Where the list opens
Only in text properties whose text fills placeholders (a text source's text, kind `text` or
`multiline` in the inspector), never in every text field. The inspector passes a
`suggest-variables: true` flag to the field.

## Finding the placeholder being typed
On every edit and cursor move, Rust gets the text and the cursor's byte offset and looks back from
the cursor for an unclosed `{`:
- The characters between that `{` and the cursor must all be name characters (letters, digits,
  `.`, `_`, `-`, `:`). Otherwise there's no placeholder and the list closes.
- A `{` that is part of `{{` doesn't count.
- The query is the text between `{` and the cursor; the replaced range is from the `{` to the
  cursor, plus a `}` right after the cursor if there is one, so picking a name never doubles the
  brace.

This is a pure function (`text, cursor -> Option<(range, query)>`) in `variables_ui.rs` with unit
tests. The Slint side stays thin: it reports text and cursor, shows the rows it's given, and
applies the replacement.

## Cursor and replacement in Slint
`TextInput` exposes the cursor as `cursor-position-byte-offset` and has `set-selection-offsets()`.
To insert, the field selects the replaced range and the new text is written through the same path
as a typed edit, so the existing property edit command records it as one undo step. If writing the
cursor turns out not to be possible in Slint 1.18, the fallback is to set the whole text and then
`set-selection-offsets(end, end)`.

## The list
- A `PopupWindow` under the field, at most 8 rows, closed when the field loses focus.
- Names come from one Rust function shared with the macro picker: setup and shared variables,
  countdowns (`countdown:<name>`), `variables::BUILT_IN`, `variables::CHANNEL`. Ordering uses the
  existing `Matching::names`.
- Values are shortened to one line (about 24 characters). Countdowns show their time left, empty
  values show a dash.
- Keys: Up/Down move the highlight, Enter/Tab take it, Escape closes. While the list is open,
  Enter doesn't insert a newline in a multi-line field.

## Unknown placeholders
The same scan finds every closed `{name}` in the text; any name that `text_vars::fill_with` would
leave as typed is listed under the field. The check runs on edit, not every frame.

## Macro picker
`NameField` takes an optional second list of read-only names shown under a "Channel and built-in"
heading. The If condition picker passes it; Set variable and Next option don't.
