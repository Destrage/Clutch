# Tasks: add-stream-templates

## 1. Template format and builder
- [x] 1.1 `template.json` format; template folder reference resolved to the shipped folder; overlay server route
- [x] 1.2 Variables created or reused by name and type; fields bound; title and category fallbacks in the shared template script
- [x] 1.3 `templates::add`: scenes, spots filled with the user's sources, transition and moves, item animations, one undo step; tests
- [x] 1.4 Both orientations with linked scene switching; starter macros (off)
- [x] 1.5 Editable copy

## 2. The three templates
- [x] 2.1 Neon: four scenes, horizontal and vertical
- [x] 2.2 Clean: four scenes, horizontal and vertical
- [x] 2.3 Frost: four scenes, horizontal and vertical (built-in background)
- [x] 2.4 Each page checked at both sizes with long text, empty variables and no camera

## 3. App
- [x] 3.1 First run Template step (previews, channel name and topic)
- [x] 3.2 New setup "From a template" (Horizontal, Vertical, Both): the setup wizard's "Start from a stream template"
- [x] 3.3 "Add template scenes" to a canvas of the open setup

## 4. MCP and remote API
- [x] 4.1 `list_templates`, `apply_template`
- [x] 4.2 `list_macros`, `get_macro`, `run_macro`, `save_macro`, `delete_macro`
- [x] 4.3 `get_transition`, `set_transition`
- [x] 4.4 MCP tests: an agent applies a template, fills variables and saves a macro

## 5. Packaging and checks
- [x] 5.1 Templates in the Windows, macOS and Linux packages
- [ ] 5.2 GPU cost of the Live page at 1080p60 (to measure on the reference machine)
- [x] 5.3 Old setups unchanged
