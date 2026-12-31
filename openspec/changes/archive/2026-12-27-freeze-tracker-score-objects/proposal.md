## Why

A TrackerObject generates ordinary Score events but the desktop rejects it for Freeze. A composer should be able to render a grid once and later restore the same authored cells, including after reopening a project with missing media.

## What Changes

- Admit top-level TrackerObject placements on the existing supported SoundObject layers for reversible Freeze and Unfreeze.
- Keep the current render limits, grants, typed publication, batch progress and original placement identity.
- Prove isolated timing, retained grid XML, undo, redo and controlled WAV output.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` supports reversible leaf swaps for TrackerObject.
- `desktop-workbench` exposes those placements through the existing Score menu and restores inspection after undo.

## Impact

Portable Freeze eligibility and diagnostic, desktop menu availability, documentation and tests. No new controls, permissions, XML fields, public JS operations, engine changes or dependencies.
