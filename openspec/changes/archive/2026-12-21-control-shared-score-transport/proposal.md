## Why

Playing the Score and launching Clips should share one managed session.

## What Changes

- Preserve the verified shared Score and Clips owner when stopping a supported powered performance.
- Verify parked stop, replay, stale requests and teardown using real audio.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Shared transport and powered stop.

## Impact

Use existing sequenced shared control and observed native run ownership. No automatic selection of unrelated graphs, new protocol, script execution or external services. Stop on teardown and reject invalid or stale ownership. Keep unsupported profiles explicit.
