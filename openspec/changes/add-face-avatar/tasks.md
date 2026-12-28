# Tasks: add-face-avatar

## 1. Spike (decides whether the design holds)
- [x] 1.1 Read the official model cards; record license and source for each model
- [x] 1.2 Run detector and landmarks in `tract`; measure CPU, delay and accuracy on recorded clips
      (glasses, dim light, turned head, covered face)
- [x] 1.3 Write the results and the chosen models into design.md

## 2. Tracking
- [x] 2.0 ONNX Runtime without DirectML on Windows and Linux; compare its results with the spike's and
      the converted weights with Google's originals
- [x] 2.1 `estream-face` crate: thread, detection, landmarks, loss detection
- [x] 2.2 Head pose, blink and mouth opening, with smoothing
- [x] 2.3 Tests on still images and a synthetic sequence
- [ ] 2.4 Windows releases: `cargo xtask` builds with `+crt-static`, and the prebuilt ONNX Runtime then needs
      `MSVCP140.dll`. Before the app links the crate, choose and test on a PC without the Visual C++ runtime:
      load Microsoft's `onnxruntime.dll` at run time (preferred: if it can't load, only Avatar is unavailable),
      or link it as in `estream-face/build.rs` and install the runtime DLLs next to `clutch.exe`

## 3. Characters
- [x] 3.1 Depth-tested 3D renderer in `estream-gpu`, with golden-image tests
- [ ] 3.2 Cartoon characters with blink and mouth shapes (10); user approves the look
- [ ] 3.4 Realistic characters (4, then more genres), reacting to talking and blinking; user approves
- [x] 3.5 Physically based shading with built-in reflections, checked against the Blender drafts
- [x] 3.3 Main color and size (never smaller than the face; tested with a real face at 30 turns)

## 4. Camera source
- [ ] 4.1 Shared cover stage used by the Windows and Linux cameras
- [ ] 4.2 Avatar: character on transparent
- [ ] 4.3 Mask: frames matched to their own tracking result
- [ ] 4.4 Tests that no raw frame gets out: loading, failed model, lost face, slow tracker,
      cover switched on mid-stream, camera reconnect

## 5. Studio
- [ ] 5.1 Avatar, Character, Color and Size settings with hints
- [ ] 5.2 Confirm before turning the avatar off while streaming or recording
- [ ] 5.3 Warn when another source shows the same camera uncovered

## 6. Create and import
- [ ] 6.1 Part library with attachment points; recipe format; save, rename, delete
- [ ] 6.2 Create page with live preview
- [ ] 6.3 GLB import with position, size and direction
- [ ] 6.4 VRM 0.x and 1.0 import: head bone, face shapes, license shown
- [ ] 6.5 Solid head behind imported masks; limits and tests with broken files

## 7. Check
- [ ] 7.1 CPU, GPU and delay on the dev PC and a weak laptop
- [ ] 7.2 In-app check on Windows and Linux with a real camera
- [ ] 7.3 Third-party notices, docs, testing guide, release note about older versions
