## Why

Replacing one instrument while Clips run must leave the other sounding bodies and their rollback versions intact. A single stored receipt cannot establish that for two targets.

## What Changes

Bind a prepared fixed bank at Clip startup. Deliver one explicitly selected body per request with per-target confirmed state and one ordered revision stream.

## Capabilities

### Modified Capabilities

- `host-execution` — Adopt sparse shared voices independently.

## Impact

Host admission, request validation, rollback and guarded playback checks. No authorized script or protocol extension.
