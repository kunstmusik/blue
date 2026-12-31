## Why

An edit to a clip is not heard while clips play. A loop repeats the version that was compiled, and a new launch also starts the old version until playback stops. In Electron a loop takes the edited version at its next repeat. The project owner asked for the same on 2026-12-24.

## What Changes

- A looping clip switches to its edited version at its next repeat.
- A launch while clips play starts the edited version, and also a clip that was added since playback began.
- A clip that cannot be prepared keeps its last version, with a message that names it.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Clip edits during playback.
- `csd-generation`: Preparation of single clips for a running graph.

## Impact

- `rust/crates/blue-data/src/project/csd/playback/runtime/launcher.rs`
- `rust/crates/blue-host/src/engine/shared`
- `apps/blue-gpui/src/engine` and `apps/blue-gpui/src/workbench/clips`
- No XML format, dependency or C++ change
