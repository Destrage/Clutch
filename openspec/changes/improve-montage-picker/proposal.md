# Change: Find clips faster when making a montage

## Why
The first step of a new montage lists every clip in one long column, newest first, with no search,
filters or sorting. In a library of hundreds of clips that means scrolling past all of them, while
the Clips view next door can already find "valorant ace" at once. Related faults:
- Clips picked in the Clips view before pressing Make a montage are marked in the list, but can be
  far down, so it's hard to see what is in.
- The header only counts picks. It doesn't say how much video that is, though the next step asks for
  a length.
- A clip deleted while the wizard is open leaves the list but is still counted as picked, and a clip
  saved meanwhile doesn't appear.
- "Highlights from recordings" also offers the recording in progress, which isn't finished yet.

## What Changes
On the Clips tab of "1. Pick what goes in":
- **Search, Game, Tag, Show and Sort**, with the same choices and matching rules as the Clips view.
  Ctrl+F moves to the search field. The order starts as the one used in the Clips view; changing it
  here doesn't change it there. Search and filters start empty for each new montage.
- **Picks stay picked** when a search or filter hides them, so clips can be gathered over several
  searches.
- **Picked only** shows just the clips that are in. It is on at the start when the wizard was opened
  with clips from the Clips view.
- **Several at once:** Shift+click picks a range in the order shown, **Pick all shown** adds
  everything the search and filters show, and **Clear picks** starts over.
- **Header:** "8 picked · 2:40", the length of all picks together.
- **Result line and empty state** as in the Clips view: "12 of 84 clips", Clear filters, and
  "No clips match" instead of "No clips yet".
- **Up-to-date list:** new clips appear and deleted ones leave the list and the count.

On the Highlights tab: the recording in progress is left out until it is finished.

## Out of scope
- Playing a clip inside the wizard.
- Search or sorting for the recordings and highlights on the Highlights tab.
- Adding clips to a montage that already exists.
- The order clips play in, which stays "As they happened" or "Best first" in step 2.

## Impact
- Affected specs: `montage`
- Affected code: `apps/estream/src/montage.rs`, `src/clips.rs` (sharing its search, filters and
  sorting), `src/app.rs`, `ui/montage.slint`, `ui/types.slint`
