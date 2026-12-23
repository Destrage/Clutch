## 1. Model
- [ ] 1.1 Montage `intro` / `outro` (optional segment + transition, enabled flag); older files load without them
- [ ] 1.2 `Framing` enum (Frosted, Fill, Fit, Custom{x, y, scale}) on the montage, optional override per segment
- [ ] 1.3 Format: shape + size + fps choices; reframe segments when the shape changes
- [ ] 1.4 Settings: default intro and outro paths; new montages pick them up
- [ ] 1.5 Unit tests: load old files, ends stay fixed on reorder, reframe on shape change

## 2. Assemble and render
- [ ] 2.1 Assemble the timeline as intro + content + outro (timing, transitions, audio)
- [ ] 2.2 Auto-montage fills only the content between the ends
- [ ] 2.3 Frosted background pass in the montage renderer (downscaled blur + darken, zoomed copy)
- [ ] 2.4 Custom placement in `placement()`; Fill keeps the existing pan
- [ ] 2.5 Export uses the chosen size and fps; test a 16:9 source into 1080×1920 Frosted

## 3. UI
- [ ] 3.1 Montage settings: Intro and Outro pickers with preview and Clear
- [ ] 3.2 Editor: intro and outro shown pinned at the timeline ends, with on/off and Replace
- [ ] 3.3 Editor: Shape, Size and Frame rate controls; Framing choice for the montage and per segment
- [ ] 3.4 Preview: drag and scale handles for Custom
- [ ] 3.5 Export dialog shows the montage's size; presets set shape and size

## 4. Check
- [ ] 4.1 `openspec validate add-montage-intro-outro --strict`
- [ ] 4.2 Real check: a 16:9 recording into a vertical short with intro and outro, uploaded to the test YouTube channel as a Short
