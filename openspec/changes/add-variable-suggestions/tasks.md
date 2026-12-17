# Tasks: add-variable-suggestions

## 1. Names and matching
- [ ] 1.1 One function for every readable name with its group and current value (setup, shared,
      countdowns, built-ins, channel)
- [ ] 1.2 Placeholder at the cursor: `text, cursor -> Option<(range, query)>`, skipping `{{`;
      tests (start, middle, after `}`, multi-byte text, `{{`)
- [ ] 1.3 Unknown placeholders in a text; tests

## 2. Text fields
- [ ] 2.1 Suggestion list on `TextField` and `TextArea` behind a `suggest-variables` flag
- [ ] 2.2 Keys (Up, Down, Enter, Tab, Escape) and click; Enter doesn't add a newline while open
- [ ] 2.3 Insert name and `}` as one edit through the property edit command (one undo step)
- [ ] 2.4 Turn it on for text sources' text in the inspector
- [ ] 2.5 "Unknown:" line under the field

## 3. Macro picker
- [ ] 3.1 If condition picker also lists Channel and built-in variables, marked read-only

## 4. Checks
- [ ] 4.1 In the app: type `{fol` in a text source, pick `followers.twitch`, see the value on the
      canvas; undo removes it in one step
- [ ] 4.2 Docs (variables.md) and TESTING.md
