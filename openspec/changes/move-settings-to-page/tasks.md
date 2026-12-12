# Tasks: move-settings-to-page

## 1. Page
- [ ] 1.1 `SettingsDialog` as a page (`as-page`), placed beside the sidebar; `"settings"` in
      the window's `page`; `close-pages()` closes it
- [ ] 1.2 Sidebar shows Settings as current; gear, Ctrl+, and "open at page" paths open the page
- [ ] 1.3 Remove the fixed 600 px height; only the page content scrolls
- [ ] 1.4 Live strip while streaming or recording, with Back to Live deck

## 2. Rows
- [ ] 2.1 `SettingRow` stacks label, control and hint at `content-width` (capped at 720 px ×
      grow); `inline` form for switches
- [ ] 2.2 Replace `scroller.page-width - 36px` sizing with `content-width`
- [ ] 2.3 Go through every page and mark switch-only rows `inline`

## 3. Stream page
- [ ] 3.1 Two panes at 1100 px and wider: destinations and accounts left, editor right; stacked
      below that

## 4. Check
- [ ] 4.1 Build; `openspec validate move-settings-to-page --strict`
- [ ] 4.2 In-app check of every page at 1920 × 1080, at the 980 px minimum width, and at Larger
      text size; opening from the gear, Ctrl+, Manage… and the status bar's AI assistant link;
      Esc returns to the Stage, and to the Live deck while live
