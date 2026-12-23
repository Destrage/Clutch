## 1. Model
- [x] 1.1 Segment `role` (content, intro, outro) pinned to the ends; older files load without it
- [x] 1.2 `Framing` (Frosted, Fill, Fit, Custom) on the montage, optional override per segment, with `pan` and `place`; old crops become a pan
- [x] 1.3 Format: shape + size + fps choices; framing is worked out when drawn, so a new shape reframes every segment
- [x] 1.4 Settings: default intro and outro paths; new montages pick them up
- [x] 1.5 Unit tests: old files, ends stay fixed on insert/move/replace/split, undo, framing math

## 2. Assemble and render
- [x] 2.1 Assemble the timeline as intro + content + outro (timing, transitions, audio)
- [x] 2.2 The automatic montage fills only the content between the ends (beat snapping leaves the intro whole, the title starts after it)
- [x] 2.3 Frosted background pass in the montage renderer (quarter-size cover copy, blur, darkened)
- [x] 2.4 Custom placement and Fill pan in `Fitted`
- [x] 2.5 GPU test: a 16:9 source into 9:16 as Fill, Fit and Frosted

## 3. UI
- [x] 3.1 New montage wizard: Intro and Outro pickers (saved as defaults), size, frame rate, framing
- [x] 3.2 Editor: intro and outro badged and pinned on the timeline; add, replace or remove in the Montage panel
- [x] 3.3 Editor: Format, Size and Frame rate controls; Framing for the montage and per segment
- [x] 3.4 Preview: drag to move and mouse wheel to resize with Custom
- [x] 3.5 Export presets: "Same as the montage" first, showing its size

## 4. Check
- [x] 4.1 `openspec validate add-montage-intro-outro --strict`
- [ ] 4.2 Real check: a 16:9 recording into a vertical short with intro and outro, uploaded to the test YouTube channel as a Short
