## 1. Canvas sizes
- [x] 1.1 Wide presets in first run, adding a canvas and Canvas settings, named and labelled as wide, with tests

## 2. Template layouts
- [x] 2.1 Wide slots in `template.json`, picked by the canvas's shape, with one scale for both axes, with tests
- [x] 2.2 Wide stage in the shared page script, covering canvases wider than 21:9
- [x] 2.3 Arena, Clean, Frost and Neon: four scenes each, with and without a camera

## 3. New setups
- [x] 3.1 "Ultrawide 21:9" in the new setup wizard
- [x] 3.2 The wide shape in `apply_template`, with a test

## 4. Check
- [x] 4.1 `openspec validate add-wide-canvases --strict`, clippy and the app's tests
- [x] 4.2 Every page drawn at 2560 × 1080, 3440 × 1440 and 3840 × 1080, with long text, empty variables and no camera
- [x] 4.3 16:9 and vertical pages look as before
- [x] 4.4 In the app: a template on a 3440 × 1440 canvas, switching between its scenes
