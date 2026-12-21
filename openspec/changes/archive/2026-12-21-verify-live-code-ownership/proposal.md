## Why

A queued evaluation can outlive the editor or performance that requested it.

## What Changes

- Keep evaluation scoped to the initiating editor and active Project Audio run.
- Verify stale evaluation withdrawal, rejection and performed audio with a controlled engine fixture.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Live Code run ownership.

## Impact

Retain user-initiated evaluation and existing trust settings. Do not add a new execution service or broaden project permissions.
