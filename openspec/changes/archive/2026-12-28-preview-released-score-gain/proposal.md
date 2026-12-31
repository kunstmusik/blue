## Why

A composer dragging a released gain should hear the provisional amount before committing it. A cancelled drag must leave the committed mix intact.

## What Changes

- Provide an isolated, receipt-bound transient amount operation on a released private Score control.
- Preserve control identity, current playback time and the distinction between provisional and saved values.
- Verify cancellation, commit, rejection, reassignment and stale writers.

## Capabilities

### Modified Capabilities

- `host-execution` — Bound the lifetime of a released gain override on the serial worker.

## Impact

Rust host worker and tests. No new native command, file format or script permission.
