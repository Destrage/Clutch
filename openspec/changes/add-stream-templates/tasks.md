# Tasks: add-stream-templates

## 1. Template format and builder
- [ ] 1.1 `template.json` format; template folder reference resolved to the shipped folder; overlay server route
- [ ] 1.2 Variables created or reused by name and type; fields bound; title/category fallbacks in `clutch.js`
- [ ] 1.3 `add_template`: scenes, spots filled with the user's sources, transition and moves, item animations, one undo step; tests
- [ ] 1.4 Both orientations with linked scene switching; starter macros (off)
- [ ] 1.5 Editable copy

## 2. The three templates
- [ ] 2.1 Neon: four scenes, horizontal and vertical
- [ ] 2.2 Clean: four scenes, horizontal and vertical
- [ ] 2.3 Frost: four scenes, horizontal and vertical (built-in background)
- [ ] 2.4 Each page checked at both sizes with long text, empty variables and no camera

## 3. App
- [ ] 3.1 First run Template step (previews, channel name and topic)
- [ ] 3.2 New setup "From a template" (Horizontal, Vertical, Both)
- [ ] 3.3 "Add template scenes" to a canvas of the open setup

## 4. MCP and remote API
- [ ] 4.1 `list_templates`, `apply_template`
- [ ] 4.2 `list_macros`, `get_macro`, `run_macro`, `save_macro`, `delete_macro`
- [ ] 4.3 `get_transition`, `set_transition`
- [ ] 4.4 MCP tests: an agent applies a template, fills variables and saves a macro

## 5. Packaging and checks
- [ ] 5.1 Templates in the Windows, macOS and Linux packages
- [ ] 5.2 GPU cost of the Live page at 1080p60
- [ ] 5.3 Old setups unchanged
