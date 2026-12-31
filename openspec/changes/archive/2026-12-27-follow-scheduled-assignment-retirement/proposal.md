## Why

A composer who disables an assignment during a supported scheduled Score expects the current voice to finish, later attacks to stop, and Undo to restore only the same owner.

## What Changes

- Propagate assignment retirement and restoration through the existing scheduled worker and the native acknowledgement path.
- Keep explicit source Apply independent from structural edits. Preserve ordinary playback fallback and reject incompatible or stale edits.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Observe assignment Use, removal and history during eligible scheduled playback.

## Impact

GPUI playback coordination, typed history intent as needed, existing Output notices and tests.
