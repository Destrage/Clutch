## 1. Page timing (first; decides whether the design holds)
- [x] 1.1 Clock script: set time, CSS and Web Animations, timers, `requestAnimationFrame`, frame number strip, still-until report
- [x] 1.2 Ask a page for time `t` through the browser host and wait for that frame
- [x] 1.3 Test: a page with a moving box, asked for times in and out of order, shows the box at the right place every time
- [x] 1.4 Measure export time added at 1080x1920 60 fps (still, start only, always moving), and the frame rate of live browser sources meanwhile; record the numbers in `design.md`

## 2. Model and rendering
- [x] 2.1 `Overlay` in `ShortTemplate` and `Montage`; older settings and montages load without one
- [x] 2.2 Layer source trait; `Renderer` draws the layer between the video and the titles
- [x] 2.3 Clip only or whole short; fades with the transitions and the end fade
- [x] 2.4 Preview (newest frame) and export (exact frame), with the failure reason passed on
- [x] 2.5 Tests: placement, span, fades, order, a layer that fails
- [x] 2.6 Exports slow down while streaming or recording

## 3. Shipped overlays
- [x] 3.1 Corner logo, Logo reveal, Name bar, Frame, in 9:16, 1:1 and 16:9
- [x] 3.2 `clutch.json` inputs, with animation None, At the start and Repeat
- [x] 3.3 Empty logo or name leaves no gap or broken image
- [x] 3.4 Animated GIF, PNG and WebP logos follow the short's time
- [x] 3.5 Included in the Windows, macOS and Linux packages

## 4. UI
- [x] 4.1 Overlay picker in the template editor: None, the four overlays, Choose a page…
- [x] 4.2 Fields from the page's inputs (text, image, color, choice, number, switch)
- [x] 4.3 First values from the setup's `logo`, `channel` and `accent`
- [x] 4.4 Show over: the clip, or the whole short
- [x] 4.5 Customize (copies the page to a folder and uses the copy)
- [x] 4.6 Export without overlay, after a failure
- [x] 4.7 Montage editor: keep the overlay, with a switch to remove it

## 5. Check
- [x] 5.1 `openspec validate add-short-overlays --strict`
- [x] 5.2 Real check: export a short with each overlay and compare frames with the preview
- [x] 5.3 Docs: website Clips page (with an example page) and the testing guide
