# Design: 3D avatar or mask instead of your face

## Context
- `CameraSource` (Windows and Linux) uploads NV12 from a shared reader thread and converts it on
  the video thread. Several sources can share one reader.
- `estream-denoise` already runs ONNX models with `tract`, pinned to `=0.23.9`.
- No renderer in the workspace uses depth yet.

## Decisions

### Part of the camera source, not a filter
`Filters` deliberately skips a filter whose file is still loading, and filters can be switched off,
reordered or removed. Any of those would show the face. The cover is therefore applied inside
`CameraSource`, before `frame()` returns anything. Filters, transitions, previews, recordings and
the virtual camera only ever receive the covered picture. The source's existing filters still work
on top of it.

### Fail closed
With a cover on, the source has three outputs: the covered picture, the character alone, or the
character on a plain card. The raw picture is not one of them.
- **Mask:** frames wait for their own tracking result, and the mask is drawn at the position found
  in that same frame. A tracker that falls behind drops frames; it never causes an uncovered one.
- **Face lost:** Mask holds the last covered picture for up to 0.5 s, then shows the card until the
  face is found again. Avatar eases to a resting pose.
- **Changing settings:** turning a cover on drops the current raw frame at once.
- **Unknown choices:** an Avatar value from a newer version hides the camera picture.
- **Fast moves:** the steadied head can trail behind, so a mask grows until it reaches every point of
  the face found in that frame.
- **Undo and redo** can turn an avatar off too, so they ask first while live, recording or in the
  virtual camera. Macros and the remote API act at once, as they do for ending a stream.

Waiting delays the picture by the tracking time. The spike measures it; the target is 33 ms or less.

### Tracking
The MediaPipe face detector (BlazeFace short range) and Face Mesh V2 landmark model, as ONNX. Both
run on every frame: the landmark model around the last known face, the detector on the whole picture. Head pose comes from the landmarks, and blink and mouth opening from distances
between them. Smile, pursed lips, each eyebrow and where the eyes look come from a third model (Expressions,
below). Tracking runs on one `estream-face`
thread per covered camera at up to 30 fps. The video thread never waits for it.

### ONNX Runtime, not `tract`
`tract` runs both models correctly but is about six times slower on the landmark model (below), too
slow for weak laptops. ONNX Runtime (`ort`, pinned exactly: it is a release candidate) is used
for this crate only, single-threaded, CPU only, telemetry off. `estream-denoise` stays on `tract`.
On Windows it is Microsoft's own CPU build of `onnxruntime.dll`, fetched on the first build and checked
against its published SHA-256. It is loaded at run time, from the program's own folder only (Windows
has an old copy that must not be picked up). It needs four Visual C++ files that Clutch's static
release build doesn't have, so the installer puts them next to it. If it can't load, only avatars are
unavailable, and they fail closed. On Linux a CPU-only library is linked in.

## Spike result (2026-12-28)
**License:** Google's model cards for BlazeFace short range, Face Mesh V2 and Blendshape V2 each
say "Licensed under Apache License, Version 2.0". The ONNX files are third-party conversions,
also marked Apache-2.0 (`fernandotonon/QtMeshEditor-blazeface-onnx`, `-facemesh-onnx`). `tract`'s TFLite
loader can't read Google's originals (no `DEQUANTIZE`). All 325
weight arrays (1.3 million values) in the conversions are identical to Google's originals.

**Speed**, median per run, i7-12700K, release build:

| | Detector | Landmarks |
|---|---|---|
| `tract` 0.23.9, 1 thread | 4.8 ms | 28.6 ms |
| `tract` 0.23.9, 4 threads | 3.4 ms | 23.0 ms |
| ONNX Runtime, 1 thread | 0.9 ms | 4.5 ms |
| ONNX Runtime, 4 threads | 0.6 ms | 2.9 ms |

The `tract` figures include cutting the face out of the picture; the ONNX Runtime ones don't.

**Tracking** (run on `tract`; the finished tracker is below), 20 s
public-domain clips at 30 fps:

| Clip | Frames without a face |
|---|---|
| Man in glasses, talking, turned 19 to 37 degrees | 0 of 602 |
| Woman turning from the front to 70 degrees | 6 of 601 |
| Small face, standing far back, hand and microphone | 34 of 600 |

On a still portrait: brightness cut to 6%, blacked-out eyes and a covered mouth all still tracked.
With half or all of the face covered it reported no face, which is what fail closed needs.

Not covered: fast shaking, beards, very different lighting on each side, a real webcam, and whether a
wrong position is ever reported with high confidence. Task 7.2 has to check the last one.

## Tracker result (2026-12-28)
`estream-face`, ONNX Runtime, release build, i7-12700K: 7.4 ms per 640 × 480 frame including cutting out
both model inputs, about 22% of one core at 30 fps. Same clips: glasses 0 of 602 lost, turning 10 of
601, far away 29 of 600 (all at the start). Tests pass on Windows and Linux (WSL).

Found while testing:
- **Tracking can stay behind.** With a head-like shape at the old spot, the landmark model kept
  reporting a face there while the real one was visible elsewhere. Checking with the detector now and
  then left the face uncovered in between, so it runs on every frame (about 2 ms). If both the shape
  and the real face look like faces to the detector, it still counts as two people.
- **A covered face is often still reported**, in the right place. That is safe: the mask covers it.
- The landmark model has two single-number outputs. Only `Identity_1` (before the sigmoid) says
  whether there is a face; `Identity_2` is near 1 for a plain gray picture.

### Characters
Original heads scripted in Blender (`spike/characters.py` and `spike/characters_realistic.py`, first drafts in the two PNG files here)
and exported as glTF with blink and mouth-open shapes, so there is no third-party license. If more
are needed quickly, the KayKit and Quaternius packs are CC0. They are drawn 
into an antialiased target with its own depth buffer. Models are parsed off the video thread.
Masks must enclose the whole face from every angle; open designs (ninja) keep a solid head inside.

### Styles, one renderer
Anime characters use the flat shading made for VRM models (`tools/avatars/anime.py`; a material's `toon` value
is how bright its shadow is). Squashing a drawn eye left its color showing, so the lashes come down
instead and a closed eye is a shape of its own.

The Cartoon and Realistic styles use the same physically based shading (base color, metal, roughness, glow, normal map)
with a small built-in reflection picture; metal looks flat without one. The drafts were rendered in
Blender with ray tracing, so the live look will be somewhat simpler. Realistic is limited to hard
surfaces (helmets, robots, masks) for now: convincing skin, hair and creatures need a sculptor or
licensed models.

### Create your own
A saved character is a small JSON recipe (part ids and colors) in the folder `characters` of Clutch's data
folder. Imported models are copied there too. The 35 parts are built-in models around one shared head
position, so every combination fits, and every head hides a face by itself (tested).
- "My characters" is one window, opened from the camera's settings: a list, a page to create and a page to
  import, with a preview that moves by itself and never opens a camera.
- Ids of own characters are made by Clutch and checked before they become a file name.
- A camera whose character was deleted, or is on another PC, shows the Knight instead. Its list says so.
- A part from a newer version that this one doesn't have becomes the first part of that kind.

### Import
- `.vrm` (0.x and 1.0) and `.glb`. Files are copied into Clutch's data folder and parsed off the video
  thread, with limits on size, triangles, textures and bones. They are untrusted input: a bad file gives
  an error, never a crash.
- VRM names its head bone and its blink and mouth shapes, so those work by themselves. For GLB, common
  shape names are matched, and the user sets position, size and direction once.
- Hair and cloth physics are skipped at first; the upper body rests in a relaxed pose.
- In Mask, an imported model may have holes or be too small. A solid head shape is always drawn behind
  it, so the face stays covered whatever the model looks like.
- The license stored in a VRM file is shown before the import is saved.

### Little light
The first try on a real camera, in a dim room, shook, and the mouth never closed. What changed:
- The models get a brightened picture (up to 8 times, black level taken off, noise averaged). The shown
  camera picture isn't touched.
- The face picture is combined with the ones before it (`calm.rs`). Where nothing moves, a new frame adds a
  quarter; where a lip or eyelid moves, it is used as it is. The noise estimate starts at nothing and grows
  slowly, so a head that suddenly leaves counts as a change and isn't kept alive by the old picture.
- Head turn comes from about 30 points that hardly move with the expression, not from four. The chin is
  not one of them, so talking doesn't make the head nod.
- Smoothing measures the noise. Without noise it adds almost no delay; with noise it holds still
  whatever turns back from frame to frame, and still follows moves that go further or go on.
- The gap between closed lips and the usual smile and eyebrow height are learned per person.
- A still head with camera noise at 40% light: the shown turn changed 1.9 degrees per frame before and
  0.12 now (`steadiness` in `estream-face/tests/tracking.rs`).
- In Avatar only, the size follows the eyes alone; the outline of the face is only needed to cover it.

### Expressions
Distances were too coarse for a smile or a single eyebrow. Google's Blendshape V2 model turns 146 of the
landmarks into 52 movements of the face. `shapes.rs` reads the weights from Google's original file and does
the sums itself, so there is no conversion to compare; a test checks that the file is the one the weight places
belong to. It adds about 3 ms per frame.
- Smile, pursed lips, eyebrows and gaze are measured from the person's usual face, learned while they are
  on camera, because the model reads some resting faces as slightly smiling or frowning.
- These values are smoothed over 70 ms. In heavy camera noise that cut the eyebrows' shaking to about a third.
- Blinks and mouth opening keep the earlier method, which was confirmed on a real camera.

### Name
"Avatar" is both the setting and the public name. The two choices say what happens ("Avatar only",
"Mask on my face"), and design notes keep "cover" for the privacy rule.

### Mask limits, said in the UI
Mask follows one face. Other people in view stay visible, as do hair outside the mask, the body and
the room. The setting's hint says so and recommends Avatar for full privacy.

## Risks
- **Fast or sideways head movement** loses tracking. The result is the card, not the face.
- **CPU on weak laptops.** Measured before release; tracking can drop to 15 fps.
- **Going back to an older version** shows the plain camera. Release notes say so.
