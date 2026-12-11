## 1. Settings
- [x] 1.1 `DetailSets` in `Settings` and `setup_sets` on `DestinationConfig`; `own_details` and
      `keep_setup_details` take the set (tests)
- [x] 1.2 Migration: `setup_details` becomes the set "Default", chosen (test with old settings)
- [x] 1.3 Set save-as-new, rename (case-insensitive unique), delete (not the last) (tests)
- [x] 1.4 Setup rename and delete move or drop the sets (tests)

## 2. Go live
- [x] 2.1 Fill the window from the chosen set; hotkey, macro and remote starts use it (tests)
- [x] 2.2 Going live and Save store into the chosen set and make it the setup's chosen one

## 3. Window
- [x] 3.1 Details dropdown in the Go live window, Stream details and Edit details
- [x] 3.2 Save as new and Rename name field with the "already used" message; Delete disabled for
      the last set
- [x] 3.3 Choosing a set refills every section

## 4. Check
- [x] 4.1 `cargo fmt -p estream`, `cargo clippy`, `cargo test` for `estream`
- [x] 4.2 In the app: save as new (empty and taken names refused), switch sets, rename, delete,
      restart and see the sets kept (checked 2026-12-11 with a copy of real settings)
- [ ] 4.3 While live, apply a set and see the title change on YouTube without reconnecting
