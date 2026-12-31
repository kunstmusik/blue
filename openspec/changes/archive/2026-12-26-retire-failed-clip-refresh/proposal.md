## Why

A worker failure during a Clip edit can leave an old prepared revision ready to send or a new edit waiting on a worker that has gone away. Reusing the old fingerprints can skip an Undo.

## What Changes

Retire the affected pass on refresh coordination failure, wake both participants and reject stale work before sending it. Preserve a successful engine acknowledgement in the comparison baseline even when a newer edit is waiting.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Clip refresh failure recovery.

## Impact

Phase 214d affects managed Clip playback only. Keep the saved project, local history, engine protocol and ordinary Stop semantics unchanged.
