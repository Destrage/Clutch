# Design: Named stream details within a setup

## Storage
Details stay on each destination, so renaming or removing a destination keeps working as it does
now. The list of sets and the chosen one live once per setup in `Settings`:

```rust
// Settings
pub detail_sets: BTreeMap<String /* setup */, DetailSets>,

pub struct DetailSets {
    pub names: Vec<String>, // display order; never empty once created
    pub chosen: String,
}

// DestinationConfig: replaces `setup_details: BTreeMap<String, StreamDetails>`
pub setup_sets: BTreeMap<String /* setup */, BTreeMap<String /* set */, StreamDetails>>,
```

`own_details(setup)` becomes `own_details(setup, set)`, and `keep_setup_details` takes the set.
A setup with no `DetailSets` entry acts as if it had `["Default"]` chosen, so new setups need no
write until they are saved.

## Migration
On load, `setup_details` (still read through `#[serde(default)]`, never written again) is moved
into `setup_sets[setup]["Default"]`, and `detail_sets[setup]` is set to `["Default"]`. This follows
the same pattern as the dual-format migration and is covered by a test. Older Clutch versions
ignore the new fields and lose the sets, as they already do for other new settings.

## Rename and delete
- Renaming a set renames the key in every destination's `setup_sets[setup]` and in `names`/`chosen`.
- Deleting a set removes it everywhere. The command is refused when it is the last set.
- Setup rename and delete (`rename_setup_details`, `remove_setup_details`) move or drop both
  `detail_sets[setup]` and every destination's `setup_sets[setup]`.

All of these go through the UI-thread settings path that Save uses today; nothing touches the
real-time threads.

## Go live window
- New properties: `sets: [string]`, `chosen-set: int`, and callbacks `choose-set(int)`,
  `save-as-new-set(string)`, `rename-set(string)`, `delete-set()`.
- `choose-set` refills the sections with the same function that fills the window on open, from
  that set (falling back to the channel or last details per section, as today). Edits not yet
  saved are discarded, with no prompt, as when closing the window.
- Save as new and Rename open a small name field in the window, with the "name already used"
  check (case-insensitive) next to it.
- While live, the window's existing Save path applies the details. Only the set choice is new.
