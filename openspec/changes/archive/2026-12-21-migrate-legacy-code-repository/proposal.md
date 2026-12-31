## Why

The Rust editor currently requires Electron to migrate existing XML.

## What Changes

- Migrate an eligible existing codeRepository.xml exactly once into the shared SQLite schema and record provenance atomically.
- Verify compatible XML, ordering and text, respect interrupted state, preserve legacy bytes and test retry, stale writers and rollback.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Legacy code repository migration.

## Impact

Keep shared schema version 1. Check legacy sidecar state and transact on a current snapshot. Never rename or unconditionally replace a database held by a peer.
