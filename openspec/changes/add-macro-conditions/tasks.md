# Tasks: add-macro-conditions

## 1. Model
- [ ] 1.1 `Step::If`, `Condition`, `Test`; serde with old files unchanged; tests
- [ ] 1.2 Condition checks for every variable type, scenes and outputs; tests
- [ ] 1.3 Unknown steps load as raw JSON, the macro switched off, and save back unchanged; tests

## 2. Runner
- [ ] 2.1 Frame stack, branch push/pop, waits inside branches; tests
- [ ] 2.2 Errors for conditions that don't fit, Otherwise runs; tests

## 3. Macro editor
- [ ] 3.1 Rows with depth and role; tree to rows and back by path
- [ ] 3.2 If row (variable, scene or output; test; value), Otherwise row, add step in a branch
- [ ] 3.3 Move in and out of branches; removing an If with steps asks first

## 4. Checks
- [ ] 4.1 The game example: one macro sets accent, logo and scene for Apex and for PUBG
- [ ] 4.2 Old macros and shared macros load and run unchanged
