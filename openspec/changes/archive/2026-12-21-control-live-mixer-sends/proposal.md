## Why

A running route graph cannot yet update an existing post-fader send.

## What Changes

- Allow a supported existing post-fader send to adopt level and enablement changes in one managed performance.
- Verify audible contribution and bypass, owner and revision checks, rejection and recovery.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Managed post-fader send controls.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
