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
- [ ] 2.4 Windows releases: Microsoft's `onnxruntime.dll` (1.24.4, checksum checked) is loaded at run time from
      the program's folder, with the Visual C++ files it needs next to it. Left: install on a PC without the
      Visual C++ runtime
- [x] 2.5 Dim light: steady head, a mouth that closes, smile and eyebrows; confirmed on a real camera

## 3. Characters
- [x] 3.1 Depth-tested 3D renderer in `estream-gpu`, with golden-image tests
- [x] 3.2 Cartoon characters with blink and mouth shapes (13); look approved, fox and android removed on request
- [x] 3.4 Realistic characters (4, then more genres), reacting to talking and blinking; look approved
- [x] 3.5 Physically based shading with built-in reflections, checked against the Blender drafts
- [x] 3.3 Main color and size (never smaller than the face; tested with a real face at 30 turns)

## 4. Camera source
- [x] 4.1 Shared cover stage used by the Windows and Linux cameras
- [x] 4.2 Avatar: character on transparent
- [x] 4.3 Mask: frames matched to their own tracking result
- [x] 4.4 Tests that no raw frame gets out: loading, failed model, lost face, slow tracker,
      cover switched on mid-stream, camera reconnect

## 5. Studio
- [x] 5.1 Avatar, Character, Color and Size settings with hints
- [x] 5.2 Confirm before turning the avatar off while streaming or recording
- [x] 5.3 Warn when another source shows the same camera uncovered

## 6. Expressions, import, anime characters, create (in this order, agreed 2026-12-29)
- [x] 6.1 Expressions (smile, eyebrows, mouth shapes) read by a model from the landmarks instead of distances;
      license checked, read from the original file without a conversion
- [x] 6.2 VRM 0.x and 1.0 import: head bone, face shapes, license shown
- [x] 6.3 Anime shading (flat colors, clean shadow edges), face shapes and textures in the renderer
- [x] 6.4 GLB import with position, size and direction
- [x] 6.5 Solid head behind imported masks; limits and tests with broken files
- [x] 6.6 Anime characters, our own designs built in Blender: girl, boy, cat ears, fantasy. Drafts approved
      by the user (2026-12-29), eyes that close to a line
- [x] 6.7 Create your own: part library with attachment points; recipe format; save, rename, delete
- [x] 6.8 Create page with live preview

## 7. Check
- [ ] 7.1 (dev PC: tracking about 14 ms per frame, on its own thread) CPU, GPU and delay on the dev PC and a weak laptop
- [ ] 7.2 In-app check on Windows and Linux with a real camera
- [ ] 7.3 Third-party notices, docs, testing guide, release note about older versions
