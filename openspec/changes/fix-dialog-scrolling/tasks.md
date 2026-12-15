## 1. Fixed header and footer
- [x] 1.1 `Modal`: optional header and footer that stay put, with one scrolling body between them
- [x] 1.2 Go live (stream details): header and button row fixed; platform sections fill the rest
  and are the only scroll area
- [x] 1.3 Other dialogs with buttons use the fixed footer: first-run setup, OBS import, Share,
  canvas settings, templates, shader, go-live checks, sign-in, setups, recovery, game audio
- [x] 1.4 Stats and Add a source: the list is the dialog's body (no second scroll area); no
  guessed heights (Go live 330 px, Add a source 140 px)
- [x] 1.5 Shader code box: scrolls inside its height (or grows), all code reachable

## 2. Wheel hand-off
- [ ] 2.1 A list scroll area inside another passes the wheel to the outer one at its ends
  (dropdown lists excepted). Open: Slint 1.18's Flickable keeps the wheel at its end
  (it lets it through only when it can't scroll at all), so a hand-off needs a change in Slint
  or our own wheel handling. After 1.1 to 1.4 no dialog nests scroll areas.

## 3. Checks
- [ ] 3.1 Short window and 150% zoom: Go Live and the Details picker stay visible while the
  sections scroll; one scroll area only
- [ ] 3.2 Same check for Stats, Add a source (Larger text), Shader with long code, and the
  first-run setup on a short window
