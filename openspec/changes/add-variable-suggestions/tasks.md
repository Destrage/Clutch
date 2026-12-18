# Tasks: add-variable-suggestions

## 1. Names and matching
- [x] 1.1 One function for every readable name with its group and current value (setup, shared,
      built-ins, channel); countdowns are listed by their own name, which already shows the time
      left
- [x] 1.2 Placeholder at the cursor: `text, cursor -> Option<(range, query)>`, skipping `{{`;
      tests (start, middle, after `}`, multi-byte text, `{{`)
- [x] 1.3 Unknown placeholders in a text; tests. Channel names count as known before their first
      value arrives (text sources now show them empty instead of as typed)

## 2. Text fields
- [x] 2.1 Suggestion list on `TextField` and `TextArea` behind a `suggest-variables` flag
- [x] 2.2 Keys (Up, Down, Enter, Tab, Escape) and click; Enter doesn't add a newline while open
- [x] 2.3 Insert name and `}` as one edit through the property edit command (one undo step)
- [x] 2.4 Turn it on for text sources' text in the inspector
- [x] 2.5 "No variable named" line under the field

## 3. Macro picker
- [x] 3.1 If condition picker also lists Channel and built-in variables (it already did; no
      read-only label, since conditions only read)

## 4. Checks
- [ ] 4.1 In the app: type `{fol` in a text source, pick `followers.twitch`, see the value on the
      canvas; undo removes it in one step
- [ ] 4.2 Docs (variables.md) and TESTING.md
