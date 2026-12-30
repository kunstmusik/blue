## Why

Six substantial test suites share files with their production owners. Separating them lets maintainers review session, example recovery, dialog, playback and native protocol behavior without scrolling past long test fixtures.

## What Changes

- Extract the private test modules beside their desktop and host owners. Retain the same test IDs, ignored cases and CI filters.
- Preserve fixture targets and verify both the file dialog guard and its rejection example. No new test discovery mechanism or speed claim.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. This applies the current Rust development convention to additional suites.

## Impact

Only Rust test organization changes. Production desktop and host code, packaging, native file pickers, engine access and project behavior remain the same.
