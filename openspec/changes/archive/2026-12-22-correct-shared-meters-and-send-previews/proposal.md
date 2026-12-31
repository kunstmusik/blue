## Why

An independent review of `c69bd3c28` found that a refused Send preview can leave the engine at an uncommitted amount and that powered Project Audio loses its meters after a Blue Live or MIDI Input edit. It also found that the records claim shared meters for Score playback that can never use them, because an enabled mixer already requires the ordinary writer.

## What Changes

- Restore committed Send amounts after a refused preview write, with a bounded retry and an honest notice when the engine keeps refusing.
- Track the amounts of an applied routing revision even when a newer edit has superseded it.
- Keep meters matched to a powered session after its document advances through an input edit.
- Discard queued meter frames at transport transitions and the readings that arrive with a new pass.
- Correct the requirements, evidence, parity notes and tests to describe where shared meters actually apply.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Scope of shared meters, meter continuity after input edits and refused or superseded Send previews.
- `host-execution`: Meter frames received before an acknowledged transition.
- `csd-generation`: Profiles that support a metering request with an enabled mixer.

## Impact

- `apps/blue-gpui/src/engine/live.rs`, `engine/live/mixer.rs`, `engine/server.rs` tests and `engine/server/launcher.rs`
- `rust/crates/blue-host/src/engine/unix.rs`, `unix/{clips,scheduled,stock,track_media,meters}.rs` and scripted peer tests
- `rust/crates/blue-data/tests/runtime_meters.rs`
- No wire format, CSD output, C++ or dependency change
- Shared ownership of mixer gates, levels and pan for Score playback stays a separate change
