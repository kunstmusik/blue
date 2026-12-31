## Why

Overlapping Track recordings need independent playback cursors, confirmed publication and lifetime ownership.

## What Changes

- Install each prepared recording with an exact acknowledgement and run qualified events on independent readers.
- Verify real output, identity, playback replacement between runs, failures, resource retirement and teardown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Concurrent scheduled Score readers.

## Impact

Use the existing native shared Track media contract and observe receipts before publishing. Preserve explicit fallback for unsupported profiles and avoid retrying uncertain commands.
