# Tasks: add-clutch-pages

Done in the first version and kept:
- [x] 0.1 Serve local pages through Clutch (`/p/<token>/<source>/...`, folder confinement, tests)
- [x] 0.2 `/clutch.js` page script
- [x] 0.3 `clutch.json` parsing to settings, read again when it changes
- [x] 0.4 On air per source, `air` / `outputs` / `transition` messages
- [x] 0.5 Frame rate cap off air, Reload when shown
- [x] 0.6 Sound analysis (mixer sink, lock-free ring, FFT worker)
- [x] 0.7 Text placeholders
- [x] 0.8 Countdown parsing (minutes or a clock time), Countdown ends detection

## 1. Variables
- [x] 1.1 `Variable`, `VarKind`, `VarValue` model; `Project.variables`; read the old `info` into it; serde tests
- [x] 1.2 Commands: `SetVariables`, `AddVariable`, `RemoveVariable`, `UpdateVariable` with undo
- [x] 1.3 Built-in read-only values (uptime, time, title, category)
- [x] 1.4 Shared variables file, like shared macros

## 2. Binding
- [x] 2.1 `SourceDef.bindings`; `BindSetting` command
- [x] 2.2 Engine resolves bindings before create/update, by the table in design.md; re-updates bound sources on change; a countdown in a text setting becomes `{name}`, which text sources keep counting
- [x] 2.3 Fit rules (which variable kinds fit which setting kinds); unbind on remove (a retyped variable keeps its bindings and its value is converted to each setting's shape)
- [x] 2.4 Inspector: link button per setting, variable picker, Make a variable from this, bound view with Unbind

## 3. Variables panel
- [x] 3.1 Dock like the Soundboard, toolbar button and `variables.toggle` action
- [x] 3.2 Editors per type; pending edits, Apply (one undo step), Revert
- [x] 3.3 Add, rename, retype, reorder, share, remove
- [x] 3.4 Countdown Start (minutes or time) and Stop
- [x] 3.5 Remove the Stream info list from the live panel

## 4. Pages
- [x] 4.1 `inputs` (and `fields`) as `field_<id>` settings; `"variable"` suggestions; Connect to variables
- [x] 4.2 `variables` message replaces `info`; `Clutch.on("inputs" | "variables")`
- [x] 4.3 "Page can change variables" and `Clutch.set`, type-checked, with `error` replies

## 5. Automation, API
- [x] 5.1 Macro steps Set variable (by variable), Start/Stop countdown, Reload page; triggers Countdown ends, Variable changes
- [x] 5.2 Vendor requests and MCP tools: list, create, set variables; start/stop countdown; reload page

## 6. Check
- [ ] 6.1 Port the DestrageX pages to inputs bound to variables; drop `config.js` and the precomputed spectrum
- [ ] 6.2 One Apply updates both canvases; a text source and an image source bound to variables follow too
- [ ] 6.3 Old setups and pages open unchanged
- [ ] 6.4 Look over the Variables panel, Inspector binding and macro editor in the app
