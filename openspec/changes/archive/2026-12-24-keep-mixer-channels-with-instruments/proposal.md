## Why

The project owner added an instrument to a new project and got no mixer channel. Electron keeps one source channel for each Orchestra instrument. GPUI never creates one, and it refuses to remove an instrument or a Track that has one. The owner also found the window of a new effect too large.

## What Changes

- Give each Orchestra instrument its own mixer channel, and keep the two together when an instrument is added, pasted, imported, renumbered, renamed or removed.
- Remove a linked Track with its channel in one step instead of refusing.
- Keep playback running after every Mixer edit.
- Start new projects with Electron's panning and Track Mute and Solo defaults.
- Open an effect without controls in a smaller window.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: Mixer channels follow instruments and Tracks.
- `desktop-workbench`: Window size of an empty effect.

## Impact

- `rust/crates/blue-data/src/project/{instrument,mixer,score}`, their WASM and differential tests
- `apps/blue-gpui/src/workbench/{orchestra,mixer,bsb,effects}`
- No XML format, dependency or C++ change
