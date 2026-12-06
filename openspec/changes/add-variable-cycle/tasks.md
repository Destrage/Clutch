# Tasks: add-variable-cycle

## 1. Model and runner
- [ ] 1.1 `Step::CycleVariable { key, back }`; serde; tests
- [ ] 1.2 Next and previous for choices (wrapping) and on/off; error for other types; tests
- [ ] 1.3 Setting goes through the same command as Set variable, so Variable changes triggers fire; test

## 2. Editor
- [ ] 2.1 "Next option" step with the variable picker (choices and on/off only) and Next / Previous

## 3. Checks
- [ ] 3.1 A hotkey macro cycles `game` and the If macro on `game` follows
