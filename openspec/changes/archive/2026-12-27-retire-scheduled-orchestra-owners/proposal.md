## Why

During a scheduled Score, clearing Use or removing an Orchestra assignment should stop later attacks without cutting off an existing note. Restoring the assignment should let future attacks start again. Reusing its number must never take ownership of old events.

## What Changes

- Use the existing engine operation for retiring one assignment and restoring that same owner.
- Check eligibility against the original document and running Score. Keep matching voices and their Mixer path through release.
- Test capability fallback, stale requests and actual scheduled audio separately from desktop dispatch.

## Capabilities

### Modified Capabilities

- `host-execution` — Withdraw and restore one admitted Orchestra owner.

## Impact

Portable identity checks and blue-host scheduling and protocol tests for a single numeric GenericInstrument. No new native engine command or UI entry.
