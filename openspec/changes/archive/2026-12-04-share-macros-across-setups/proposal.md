# Change: Macros shared across setups

## Why
Macros are saved inside each setup, so a macro made in "General" is missing in "Apex" and has
to be built again. Most macros (start the replay buffer when going live, save a clip on a
hotkey, mute the mic on BRB) are the same in every setup. Reactions solved the same problem in
0.13.1; macros should work the same way.

## What Changes
- **Shared by default:** new macros are kept in one file of their own (`macros.json` next to the
  setups' folder, like `reactions.json`) and appear in every setup.
- **Only in this setup:** a macro can be switched to "Only in this setup" in its editor. It is
  then saved with that setup and shows only there. Switching it off makes it shared.
- **Scenes and sources by name:** setups have their own scenes and sources, so steps and
  triggers of a shared macro also keep the scene's or source's name. When a setup opens they
  are matched by name. A step whose scene or source isn't in the open setup is skipped when the
  macro runs, and the macro shows "Needs scene BRB" (or the source) in the list.
- **Existing macros stay where they are:** on first start after updating, macros already in a
  setup are marked "Only in this setup", since their steps point at that setup's scenes. The
  user shares one with a single switch.
- **Hotkeys:** a shared macro's hotkey works in every setup. A setup-only macro with the same
  hotkey is reported as a conflict, as two macros with one hotkey are today.

## Impact
- Affected specs: automation
- Affected code: `estream-project` (`Macro::setup_only`, names next to ids in steps and
  triggers, shared file), `apps/estream` (load/save of shared macros, name matching on setup
  open, editor switch, "Needs …" warning), remote API and MCP macro listing (shared macros are
  listed in every setup)
- Setup files keep a copy of the shared macros, replaced by the shared file when a setup opens,
  so older Clutch versions still open the setup with its macros.
