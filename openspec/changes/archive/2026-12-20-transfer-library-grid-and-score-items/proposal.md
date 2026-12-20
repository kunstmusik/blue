## Why

A composer needs to reuse existing library or Score material and arrange a finite passage from a scene.

## What Changes

Transfer eligible library SoundObjects and root Track placements to bins, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject conflicts before publication.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Resolve the source and target at commit.
- `desktop-workbench` — Clip transfers in the Clips panel.

## Impact

Phase 97 affects blue-data, the WASM and JavaScript adapters, GPUI and regression coverage. Preserve existing XML and Electron release defaults.
