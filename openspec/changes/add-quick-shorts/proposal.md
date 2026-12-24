# Change: Make a short from a clip, with short templates and sharing

## Why
Turning one good clip into a short takes too many steps today: start a montage, pick the clip,
set the shape, framing, intro and outro, export, find the file, then upload it by hand with a
title. People who post shorts do this for every clip, the same way each time. They want to pick a
clip, press one button, and get a vertical short with their usual intro, outro and look, then
send it to YouTube or save it for TikTok, Instagram or Facebook.

## What Changes
- **Short templates:** a saved set of choices for shorts, with a name: shape, size and frame
  rate (9:16 1080p60 by default), framing (Frosted by default), intro and outro clips, end fade,
  and the text to post with: a title pattern (for example `{title} #shorts`, with `{title}`,
  `{game}` and `{date}`), a description, tags and YouTube privacy. The user can make, rename,
  edit and delete templates, and mark one as the default. A first template comes from the
  current montage defaults (the saved intro and outro).
- **Make a short** on a clip or recording in the Clips view (the details panel, and the
  right-click menu): opens a short panel for that clip with:
  - the template picker (or none: plain 9:16 Frosted with no intro or outro);
  - the part of the clip to use, starting from its trim range;
  - a preview of the short (the montage preview: intro, clip, outro, framing);
  - title, description and tags filled in from the template, editable for this short.
  The short is a montage (one content clip between the template's intro and outro), saved with
  the other montages, so it can also be opened in the full editor for more changes.
- **Share** from the short panel:
  - **Save:** exports the short to the montage folder and shows it in the file manager.
  - **YouTube:** exports, then uploads it to the signed-in YouTube channel as a Short, with the
    title, description, tags and privacy (private, unlisted or public; the template's choice,
    unlisted by default). Upload progress shows in the panel, and it can be cancelled. When it
    is done the panel shows the video's link, with Open and Copy.
  - **TikTok, Instagram, Facebook:** exports, shows the file in the file manager, copies the
    title and tags to the clipboard, and opens that site's upload page in the browser. Clutch
    doesn't post to these platforms itself (their APIs require app reviews that keep posts
    private until passed).
- **Upload limits:** uploads to YouTube count against the Google API quota of the client used.
  On Clutch's shared client the daily number of uploads is small; when the quota runs out the
  panel says so, keeps the exported file, and offers the YouTube Studio upload page instead.
  People who set their own Google client in Settings use their own quota.

## Impact
- Affected specs: `montage` (adds short templates, Make a short, sharing).
- Affected code:
  - `apps/estream`: Clips view details panel and menu, a short panel, the short template list
    (settings), YouTube video upload (resumable `videos.insert`).
  - `crates/estream-montage`: building a montage from one clip and a template.
- YouTube sign-in: the existing `youtube.force-ssl` scope allows uploads; no new consent.
- Settings gain a list of short templates; older settings load with none and get the first one
  from the saved intro and outro.
- Risks:
  - Google's documentation disagrees on whether uploads from an unaudited API project are kept
    private. The first real upload checks this. If they are, the YouTube choice is marked as
    uploading privately until the project passes the YouTube API audit, and the TikTok-style
    flow (YouTube Studio upload page) is offered alongside.
  - Uploads use a lot of the shared daily quota.
