## 1. Model
- [x] 1.1 `ShortTemplate` in settings (format, framing, intro, outro, end fade, title pattern, description, tags, privacy) with a default; older settings load with none
- [x] 1.2 First template made from the saved montage intro and outro
- [x] 1.3 Title pattern filling (`{title}`, `{game}`, `{date}`)
- [x] 1.4 Build a short montage from one clip range and a template (`estream-montage`)
- [x] 1.5 Unit tests: templates load and default, pattern filling, short montage layout

## 2. YouTube upload
- [x] 2.1 Resumable `videos.insert` upload on a background thread (title, description, tags, privacy, category), with progress and cancel
- [x] 2.2 Plain errors: quota used up, signed out, network; keep the file
- [x] 2.3 Unit tests for the request body and error mapping

## 3. UI
- [x] 3.1 Make a short in the clip details panel (the Clips view has no right-click menu yet, so the button is the way in)
- [x] 3.2 Short panel: template picker, part of the clip, preview, title, description, tags, privacy
- [x] 3.3 Share row: Save, YouTube (progress, link, Open, Copy), TikTok, Instagram, Facebook (file shown, text copied, upload page opened)
- [x] 3.4 Short templates: create, rename, edit, delete, default
- [x] 3.5 Open in editor

## 4. Check
- [x] 4.1 `openspec validate add-quick-shorts --strict`
- [x] 4.2 Real check: a short from a clip with a template, uploaded to the test YouTube channel; note whether it stays private (2026-12-24: 38 s 9:16 short with intro/outro uploaded to @Destrosphere; YouTube listed it under Shorts and kept it Unlisted, not forced private)
- [x] 4.3 Docs: website Clips/Montages pages and the testing guide
