## Why

Control changes must remain bound to the installed parameter after playback starts.

## What Changes

- Verify a supported parameterized playback path across a change, refusal and recovery without mutating authored automation.
- Compare managed PCM with the intended parameter values and check stale session behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Parameterized performance integrity.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
