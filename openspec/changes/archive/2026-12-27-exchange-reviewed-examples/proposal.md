## Why

The generation inventory detects changes to unchanged originals. It cannot establish whether an edit made with Electron's data model survives a Rust edit and a return to Electron.

## What Changes

- Exercise two reviewed examples in both directions using live TypeScript, native Rust and both WASM hosts.
- Check distinct edits, undo, redo, complete canonical saves and both generated CSD profiles independently of desktop playback.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` checks authored exchanges separately from original-file coverage.

## Impact

Portable differential tests only. Leave the original manifest, grants, production code and release defaults unchanged.
