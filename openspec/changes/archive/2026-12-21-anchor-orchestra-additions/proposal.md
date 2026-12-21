## Why

The arrangement menu and the actual patch can disagree about the insertion slot. Tests should reflect observable behavior.

## What Changes

- Preserve the observed assignment order, numbering, identity and reference rules when adding, pasting or importing into the Orchestra.
- Compare all five instrument kinds and cover an occupied interval, Track and Mixer reservations, cancellation, replay and canonical reload.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Arrangement additions and transfer destinations.

## Impact

Compare the Electron ArrangementContextMenu and the project patch at packages/blue-app/src/shared/project-editor/patch-document.ts, including the distinction between appending an Add and anchored import. Keep the existing typed command boundary.
