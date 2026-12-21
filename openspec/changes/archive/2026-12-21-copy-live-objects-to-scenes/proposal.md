## Why

A live phrase needs an explicit destination in the scene launcher.

## What Changes

- Allow a supported Blue Live object to be copied to a chosen Track and scene with the Clips destination dialog.
- Test copy independence, changed destinations, cancellation, occupied cells and project undo.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Copy Live Space material to Clips.

## Impact

Reuse the transfer owner, revision and occupancy checks. This action does not infer scene structure from Live Space.
