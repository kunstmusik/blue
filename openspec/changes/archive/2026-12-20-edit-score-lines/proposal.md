## Why

Edit line definitions and points directly on the Score, retaining authored curves and explicit compiler limitations.

## What Changes

- Enable eligible creation, reversible line definitions and point edits with native and WASM tests.
- Provide line selection, add and remove, properties and a graph with point editing and cancellation.
- Check detached and stale requests, save/reload, undo and redo, and document generation coverage.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — LineObject and ZakLineObject editors.

## Impact

Reuse the typed SoundObject content command and previous placement identity. Preserve authored order, shared x coordinates and endpoint semantics. Keep point gestures local until validated release. No new executor. Keep unsupported generation diagnostic for Zak until tested independently against Electron.
