# Tasks: add-gpu-selection

## 1. Adapter selection
- [x] 1.1 Enumerate GPUs with name, vendor/device id, which displays they drive, and their encoders
- [x] 1.2 Selection by setting, with fallback to Automatic and a one-time toast
- [x] 1.3 Automatic rules and their logged reason, with a test per case
- [x] 1.4 Capture interop and the UI/engine device pair on the chosen adapter

## 2. Encoder on another GPU
- [x] 2.1 Encoder list per GPU
- [x] 2.2 Encoders on another GPU get frames through system memory at output size, once per output frame (shared texture deferred, see proposal)
- [x] 2.3 Optimize for this PC recommends the integrated encoder on hybrid laptops

## 3. UI
- [x] 3.1 Graphics card row on Settings → Performance, restart note, display warning, reason text

## 4. Check
- [ ] 4.1 Tests (done: Automatic rules, choice, missing GPU, QSV recording while compositing on NVIDIA, display capture on a GPU without the screen); hybrid laptop (GTX 1650 Ti + Intel UHD): each GPU, each encoder, game fps with and without Clutch live
