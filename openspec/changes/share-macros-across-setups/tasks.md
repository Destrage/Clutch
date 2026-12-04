# Tasks: share-macros-across-setups

## 1. Model
- [ ] 1.1 `Macro::setup_only` (existing macros load as setup-only); the shared file
- [ ] 1.2 Scene and source names saved next to ids in steps and scene triggers
- [ ] 1.3 Matching by name when a setup opens; unresolved steps and triggers reported

## 2. App
- [ ] 2.1 Opening a setup shows the shared macros and its own setup-only macros
- [ ] 2.2 Macro changes write shared macros to the shared file (undo as before)
- [ ] 2.3 Editor: "Only in this setup" switch; list shows "Needs scene …" / "Needs source …"
- [ ] 2.4 Runs skip unresolved steps and log them; hotkey conflicts across shared and
      setup-only macros reported
- [ ] 2.5 Remote API and MCP list shared macros in every setup

## 3. Check
- [ ] 3.1 Tests: name matching, setup-only round trip, old setup files load as setup-only; clippy
- [ ] 3.2 In-app: a shared macro made in one setup runs in another; a setup-only macro stays in
      its setup; a step for a missing scene is skipped with the warning shown
