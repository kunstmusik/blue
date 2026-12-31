## Why

The Mixer definition dialog exposes an effect’s opcode text without an editing path. Composers need changes to stay inside the same cancellable draft as the interface and effect code.

## What Changes

- Edit UDO definitions and their ordering within existing and new effect drafts.
- Validate local callers, instance identity, atomic publication, persistence, history and rendered audio.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers effect instance UDO batches.
- `desktop-workbench` covers effect dialog UDO authoring.

## Impact

Portable Mixer operations, native and WASM adapters, GPUI effect definition dialog and its tests. No library edits, routing or live engine changes.
