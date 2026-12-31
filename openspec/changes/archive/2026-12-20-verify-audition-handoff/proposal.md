## Why

Project Audio and Score audition can compete for the same engine.

## What Changes

- Maintain one playback owner when starting or interrupting a selection audition with another project audio request.
- Verify cancellation during preparation, stop and release through controlled engine checks.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Selection audition playback ownership.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
