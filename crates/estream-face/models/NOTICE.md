# Face tracking models

Both models are from Google's MediaPipe Face Landmarker, licensed under the Apache License 2.0
(see `LICENSE-APACHE`):

| File | Model | Model card |
|---|---|---|
| `face_detector.onnx` | BlazeFace (short range) | <https://storage.googleapis.com/mediapipe-assets/MediaPipe%20BlazeFace%20Model%20Card%20(Short%20Range).pdf> |
| `face_landmarks.onnx` | Face Mesh V2 | <https://storage.googleapis.com/mediapipe-assets/Model%20Card%20MediaPipe%20Face%20Mesh%20V2.pdf> |

**Changes:** converted from TFLite to ONNX. The conversions are by fernandotonon
(<https://huggingface.co/fernandotonon/QtMeshEditor-blazeface-onnx> and
<https://huggingface.co/fernandotonon/QtMeshEditor-facemesh-onnx>, Apache-2.0). Every weight array was
compared with Google's `face_landmarker.task` (float16, version 1) on 2026-12-28 and is identical.

`../tests/data/face.jpg` is a frame of a NASA interview from the space station (December 15, 2025,
iss073m263361553), public domain. It is only used by tests.
