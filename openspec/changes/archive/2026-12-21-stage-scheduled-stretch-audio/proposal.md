## Why

Scheduled stretching needs reproducible derived bytes without exposing the user's live recording to a long-running reader.

## What Changes

- Prepare immutable source and derived recordings under a bounded grant, retaining only validated media and cleaning up failures.
- Check source replacement, duplicates, output format and frame counts, cancellation, time and resource budgets.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Private prepared Track media.

## Impact

Use the existing native engine executable. Reuse the file grant and per-operation cancellation. Preserve host-free generation, no packaged script service or external network.
