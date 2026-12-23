# Change: Intro and outro clips, framing and resolution for montages

## Why
People who post shorts want each one to start and end the same way: their own intro and outro
clip around the content. Today they have to add those clips by hand to every montage. Clips
recorded in 16:9 also need a better way into a 9:16 short than black bars: a frosted (blurred)
copy of the picture behind it, a zoom that fills the frame, or their own placement. And the
export size should be the user's choice, not fixed by the preset.

## What Changes
- **Intro and outro:** the user picks an intro clip and an outro clip once (in the New montage
  wizard; they are saved for next time). Every new montage starts with them at the ends of the
  timeline; a montage can remove, add or replace either one in the editor's Montage panel.
  They play whole, stay at the ends while the content in between is edited, and the automatic
  montage fills only the middle. Each has its own transition into and out of the content.
- **Framing** when a clip's shape differs from the montage's (for example 16:9 into 9:16), per
  montage with a per-segment override:
  - **Frosted:** the whole picture in the middle, a blurred, darkened, zoomed copy of it fills
    the space above and below (or the sides). The default for new montages.
  - **Zoom to fill:** the picture is zoomed until it fills the frame; the user can slide which
    part shows (the existing pan).
  - **Fit:** the whole picture with plain bars (today's behavior).
  - **Custom:** the user drags the picture in the preview and resizes it (mouse wheel or a size
    slider); the frosted background fills the rest.
- **Resolution:** the montage's shape (Horizontal 16:9, Vertical 9:16, Square), size (720p,
  1080p, 1440p, 2160p) and frame rate (30, 60) are chosen in the wizard and the editor, and
  export uses them by default ("Same as the montage"; the YouTube and Shorts presets remain).
- The intro and outro are framed by the same rules, so a 16:9 intro works in a vertical short.

## Impact
- Affected specs: `montage` (from `add-montage-editor`).
- Affected code: `crates/estream-montage` (model, assemble, render: blur pass, export),
  `apps/estream` (New montage wizard, editor Montage panel, timeline and preview, export presets).
- Montage files gain optional fields; older files open unchanged (their crop becomes Zoom to
  fill with the same pan; no intro or outro).
