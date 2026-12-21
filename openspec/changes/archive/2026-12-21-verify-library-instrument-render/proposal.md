## Why

The Libraries inventory has no end-to-end audio result for transferring an instrument from shared storage into a project.

## What Changes

- Verify a disposable Unified Libraries GenericInstrument through project transfer, project history, save and reopen, CSD and offline rendering.
- Use existing SQLite service fixtures and managed engine PCM checks to verify the transferred sound and keep project and library state separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Library instrument transfer through disk rendering.

## Impact

Use an isolated profile and no network or audio hardware. Keep the host-dependent acceptance opt-in. Limit the result to the demonstrated instrument and transfer route.
