## Why

The editor grammar rejects valid guarded Csound definitions. Patch releases also address HTTP response limits and macOS timeouts.

## What Changes

- Pin the corrected grammar and HTTP patch, and refresh the two macro dependencies and desktop libc.
- Check grammar recognition and existing host transport behavior.

## Capabilities

No new or modified requirements. Existing compatibility contracts remain in force.

## Impact

Update build inputs for both Rust graphs, desktop parsing and host HTTP.
