## Why

A late failure or cancellation must leave the project and existing media intact.

## What Changes

- Toggle eligible ScoreObjects together through the Score menu, staging all required new media before committing the project change.
- Test partial render failure, conflicts, cancellation, stale completion, cleanup and retention of accepted recordings.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Batch Freeze artifact publication.

## Impact

The project owns one offline job and revision fence. Preserve the existing audio grant and no-overwrite policy. Sequential preparation bounds renderer resources. On publication failure remove only artifacts still owned by this job.
