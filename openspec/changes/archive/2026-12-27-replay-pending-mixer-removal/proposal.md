## Why

A composer who removes one of two pending moves can restore the authored chain with Undo. The running Score session also needs to restore that one processor to its previously sounding position while the unavailable paste and remaining moves stay pending.

## What Changes

- Recognize only immediate history replay of the exact removal for which the running pass confirmed a partial update.
- Restore the removed effect at its original Pre position on Undo and remove it again on Redo. Release the remaining change only after an eligible resolution.
- Keep interruptions, missing receipts and stale branches deferred.

## Capabilities

### Modified Capabilities

- `host-execution` — Reconcile the audible chain across a confirmed partial removal and its adjacent history steps.

## Impact

Portable placement evidence, managed Score queue and controlled GPUI playback tests. No new user command, model serialization or engine protocol.
