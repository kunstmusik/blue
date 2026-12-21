## Why

Processor execution needs per-family evidence through each supported attachment point.

## What Changes

- Verify processor semantics in Electron and portable Rust including chain order at Score, group, layer and placement scope.
- Check native and WASM generation, controlled Python execution, inert presets, muted chains and explicit unsupported dependencies.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Processor order and attachment scopes.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
