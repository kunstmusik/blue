## Why

The existing cumulative authoring scenario mixes simulated interactions and typed setup.

## What Changes

- Compare the same authoring workflow against Electron with per-step results.
- Check undo to clean, reopening, replay, WAV content and cancellation and identify unverified interactions.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Cumulative authoring comparison.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
