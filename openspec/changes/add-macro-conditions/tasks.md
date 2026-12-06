# Tasks: add-macro-conditions

## 1. Model
- [x] 1.1 `Step::If`, `Condition`, `Test`; serde with old files unchanged; tests
- [x] 1.2 Condition checks for every variable type, scenes and outputs; tests
- [x] 1.3 Unknown steps load as raw JSON, the macro won't run (and says why), and save back unchanged; tests

## 2. Runner
- [x] 2.1 Frame stack, branch push/pop, waits inside branches; tests
- [x] 2.2 Errors for conditions that don't fit, Otherwise runs; tests

## 3. Macro editor
- [x] 3.1 Rows with depth and role; tree to rows and back by path
- [x] 3.2 If row (variable, scene or output; test; value), Otherwise row, add step in a branch
- [x] 3.3 Move in and out of branches; removing an If with steps asks first
- [x] 3.4 Name fields list the variables (countdowns for countdown fields) and narrow as you type; rows fit the editor width

## 4. Checks
- [ ] 4.1 The game example: one macro sets accent, logo and scene for Apex and for PUBG
- [ ] 4.2 Old macros and shared macros load and run unchanged
