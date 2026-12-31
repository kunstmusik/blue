## Why

Project Audio can play Clips and Score in one session. A new Send must use the Score transport beat even when Clips continue independently.

## What Changes

- Verify that the existing native route ports and handoff follow project beats with shared playback.
- Admit compatible shared controls only on a peer with all required automation capabilities and a confirmed attachment.

## Capabilities

### Modified Capabilities

- `host-execution` — Confirm the shared playback clock for Mixer automation

## Impact

An ordinary seconds-based curve can sound correct at 60 BPM by coincidence. Use a different tempo, asymmetric points and a silent captured reference. Preserve project XML, startup CSD, typed history and existing runtime grants.
