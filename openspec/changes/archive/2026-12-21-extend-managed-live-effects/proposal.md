## Why

Electron can publish Mixer effect changes during playback. The managed chain currently recognizes only direct lane assignments.

## What Changes

- Extend eligible live stereo effect processing while preserving dependency checks and atomic publication.
- Exercise the additional effect with real PCM, refusal, corrected retry and history.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Managed stereo effect revisions.

## Impact

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.
