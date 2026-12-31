## Why

A stored knob may have an automated line with a decimal resolution. The running Mixer must preserve its exact evaluation while keeping manual performance smooth after the composer removes automation.

## What Changes

- Qualify bounded positive resolutions on the existing ordinary Score gain. Preserve the exact decimal through automated installation, editing and restoration.
- Keep private manual amounts independent of the curve quantizer.
- Refuse unsafe grids and projections without changing the document.

## Capabilities

### Modified Capabilities

- `host-execution` — Follow bounded decimal automation during live insertion and handback.

## Impact

Portable plan checks, Rust host projection and tests. Existing decimal automation protocol. No dependency, serialization or designer change.
