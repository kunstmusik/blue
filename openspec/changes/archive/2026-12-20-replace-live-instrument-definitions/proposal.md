## Why

Applying a definition currently invalidates the running score. The user needs to hear compatible edits while listening.

## What Changes

Replace an eligible GenericInstrument definition in a fixed score. Existing notes retain their definition and subsequent notes use the replacement.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Qualify live-orchestra-v1 startup and revision dependencies.
- `desktop-workbench` — Deliver committed edits through the running Player.

## Impact

Phase 101 affects the Rust model, native host, desktop playback and tests. Preserve project XML, portable exports, ordinary generation and Electron release defaults.
