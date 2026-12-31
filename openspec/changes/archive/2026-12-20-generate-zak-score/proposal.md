## Why

The XML and editor can retain ZakLineObject but generation used to reject it.

## What Changes

- Generate timed Zak channel writes, GEN07 tables and helper definitions without inserting a new zakinit.
- Compare authored channel, timing, clipping and phase with the Electron data implementation on native Rust and WASM.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Zak channel line generation.

## Impact

Use the existing line generation path and typed channel identities. Preserve authored initialization, keep generated instruments distinct from authored instruments, and diagnose transforms where correct clipping cannot be represented.
