## Why

The 9a56ed36af mixer writer persisted a scalar volume separately from channel level. Rust rejects files that used any value other than unity.

## What Changes

Keep the scalar as typed non-rendering metadata through editing, canonical saves and maintenance-reader exchange. Preserve existing unity migration and first-error paths.

## Capabilities

### Modified Capabilities

- `project-xml` — Preserve historical mixer metadata without altering dB gain.

## Impact

Phase 222 affects Channel persistence, migration and project exchange. Preserve release defaults, activation and permission boundaries.
