# Change: 3D avatar or mask instead of your face

## Why
Some streamers want to be on camera without showing their face. Today they can only leave the
camera out, or run a separate avatar app and capture its window. Clutch can follow the face
itself and draw a 3D character that moves with it, on the PC, with nothing uploaded.

## What Changes
- The camera source gets an **Avatar** setting:
  - **Off**: the camera as today. Default.
  - **Avatar only**: only the 3D character is shown, on a transparent background. No part of the
    camera picture is shown: not the face, the body or the room.
  - **Mask on my face**: the camera picture stays, with the character's head drawn over the
    streamer's head.
- The character follows head turns, tilts and position, blinks, and opens its mouth when the
  streamer talks.
- A **Character** choice in three styles, all original designs made for Clutch (inspired by game genres,
  never copies of characters from a game):
  - **Cartoon**: knight, space soldier, ninja, zombie, racer, robot, alien, block head, pirate,
    wizard, santa, cat, pumpkin and toast, with eyes and a mouth that copy the streamer's.
  - **Realistic**: crusader, trooper, race driver and survivor. Helmets
    have no mouth, so lights or moving parts react to talking and blinking.
  - **Anime** (added 2026-12-29): original characters in the style of virtual streamers: twin tails, headset boy, cat girl
    and dragon girl, shaded like a drawing, with eyes that close to a soft line.
- **Create your own**: pick a head shape, eyes, mouth, headwear, extras and colors from built-in parts,
  see it live, then name and save it.
- **Import your own**: a VRM avatar or a GLB model from a file. Clutch shows the author and license
  stored in the file. Models without face shapes still follow the head.
- A main color, and a **Size** that makes a mask larger to cover more hair.
- **The face is never shown by accident.** While a cover is on, a camera picture leaves the source
  only after its own face was found and covered. While the tracker loads, if it fails, or if it
  loses the face, viewers see the character on a plain card.
- Turning the avatar off while streaming or recording in the studio asks first.
- If another camera source shows the same camera without a cover, the studio warns.

### Not in this change
- Sharing characters with other users, or an online gallery.
- Sculpting or painting models inside Clutch. Import covers models made in other apps.
- Showing the streamer's real eyes and mouth on a funny character. It shows part of the face, so it
  can't share a setting that promises to hide it. A possible later style with its own label.
- Hand, arm and body tracking, and changing the voice (voice effects already exist).

## Impact
- Affected specs: video-sources.
- Affected code: new `crates/estream-face` (tracking and pose), `estream-gpu` (a small 3D renderer
  with depth), the camera sources in `estream-capture` (Windows and Linux; macOS when its camera
  source lands), `apps/estream` (settings, warnings, confirmation), third-party notices, docs.
- New dependency: ONNX Runtime (MIT), linked in. New files: two face models (5.3 MB) and the
  characters.
- Cost: about 22% of one core on the dev PC (i7-12700K) at 30 fps for tracking, only while a cover is on. Weak laptops are still to be measured.
- Settings: a camera saved without `avatar` loads as Off. An older Clutch ignores the setting and
  shows the plain camera, so the release notes must warn about going back a version.
- Roadmap: takes "face masks and avatars" out of `add-ai-features`.
