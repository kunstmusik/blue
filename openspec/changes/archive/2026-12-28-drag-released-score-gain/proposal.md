## Why

A composer dragging a released gain should hear the provisional amount before committing it. A cancelled drag must leave the committed mix intact.

## What Changes

- Route the existing gain gesture through the private preview operation for an eligible released Score control.
- Preserve control identity, current playback time and the distinction between provisional and saved values.
- Verify cancellation, commit, rejection, reassignment and stale writers.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Let a released gain follow a drag without affecting automation or other owners.

## Impact

Desktop gesture delivery and tests. No new native command, file format or script permission.
