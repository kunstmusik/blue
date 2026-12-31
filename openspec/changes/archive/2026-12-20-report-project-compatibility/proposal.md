## Why

Aggregate counts conceal changed outcomes and different files under similar names.

## What Changes

- Report individual load, canonical reload and disk and realtime generation results by path and original digest.
- Keep the existing manifest authoritative and never run project scripts during routine scans.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Per-project compatibility reporting.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
