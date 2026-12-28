# Face tracking models

The models are from Google's MediaPipe Face Landmarker, licensed under the Apache License 2.0
(see `LICENSE-APACHE`):

| File | Model | Model card |
|---|---|---|
| `face_detector.onnx` | BlazeFace (short range) | <https://storage.googleapis.com/mediapipe-assets/MediaPipe%20BlazeFace%20Model%20Card%20(Short%20Range).pdf> |
| `face_landmarks.onnx` | Face Mesh V2 | <https://storage.googleapis.com/mediapipe-assets/Model%20Card%20MediaPipe%20Face%20Mesh%20V2.pdf> |
| `face_blendshapes.tflite` | Blendshape V2 | <https://storage.googleapis.com/mediapipe-assets/Model%20Card%20Blendshape%20V2.pdf> |

**Changes:** `face_blendshapes.tflite` is Google's file, unchanged (from `face_landmarker.task`, float16, version 1;
SHA-256 `4f36dded049db18d76048567439b2a7f58f1daabc00d78bfe8f3ad396a2d2082`). The other two were converted from TFLite to ONNX. The conversions are by fernandotonon
(<https://huggingface.co/fernandotonon/QtMeshEditor-blazeface-onnx> and
<https://huggingface.co/fernandotonon/QtMeshEditor-facemesh-onnx>, Apache-2.0). Every weight array was
compared with Google's `face_landmarker.task` (float16, version 1) on 2026-12-28 and is identical.

`../tests/data/face.jpg` is a frame of a NASA interview from the space station (December 15, 2025,
iss073m263361553), public domain. It is only used by tests.
