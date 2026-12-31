## Why

Existing output switches do not cover retargeting a send to another return.

## What Changes

- Retarget an eligible send between installed return destinations with graph validation.
- Check feedback refusal, recovery, history and native output against known channel signals.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Managed send routing revisions.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
