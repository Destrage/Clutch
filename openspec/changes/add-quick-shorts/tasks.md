## 1. Model
- [ ] 1.1 `ShortTemplate` in settings (format, framing, intro, outro, end fade, title pattern, description, tags, privacy) with a default; older settings load with none
- [ ] 1.2 First template made from the saved montage intro and outro
- [ ] 1.3 Title pattern filling (`{title}`, `{game}`, `{date}`)
- [ ] 1.4 Build a short montage from one clip range and a template (`estream-montage`)
- [ ] 1.5 Unit tests: templates load and default, pattern filling, short montage layout

## 2. YouTube upload
- [ ] 2.1 Resumable `videos.insert` upload on a background thread (title, description, tags, privacy, category), with progress and cancel
- [ ] 2.2 Plain errors: quota used up, signed out, network; keep the file
- [ ] 2.3 Unit tests for the request body and error mapping

## 3. UI
- [ ] 3.1 Make a short in the clip details panel and the clip menu
- [ ] 3.2 Short panel: template picker, part of the clip, preview, title, description, tags, privacy
- [ ] 3.3 Share row: Save, YouTube (progress, link, Open, Copy), TikTok, Instagram, Facebook (file shown, text copied, upload page opened)
- [ ] 3.4 Short templates: create, rename, edit, delete, default
- [ ] 3.5 Open in editor

## 4. Check
- [ ] 4.1 `openspec validate add-quick-shorts --strict`
- [ ] 4.2 Real check: a short from a clip with a template, uploaded to the test YouTube channel; note whether it stays private
- [ ] 4.3 Docs: website Clips/Montages pages and the testing guide
