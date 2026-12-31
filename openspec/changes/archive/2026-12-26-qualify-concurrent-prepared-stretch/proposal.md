## Why

The existing Sync and Re-Pitch PCM fixture puts three readers on one Track. Multiple Tracks and tempo ramps have separate coverage. Score stretch still requires constant seconds per beat over a pass.

## What Changes

Verify overlapping prepared Sync and Re-Pitch excerpts on two independent audio Tracks at fixed tempo. Check ramp and step boundaries explicitly and retain the refusal when a stretched pass crosses a tempo variation.

## Capabilities

### Modified Capabilities

- `host-execution` — Concurrent prepared stretch on independent Tracks.

## Impact

Phase 209b affects concurrent prepared stretch. Keep existing project formats, permissions and dependencies. Variable-tempo Sync and Re-Pitch need a separate offline timing contract and PCM oracle before enabling either mode across ramps.
