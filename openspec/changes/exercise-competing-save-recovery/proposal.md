## Why

Two open windows can race a save while another draft or close request is pending.

## What Changes

Extend apps/blue-gpui/src/workbench/files_test.rs around ProjectFile in apps/blue-gpui/src/project/file.rs.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Competing saves and draft recovery.

## Impact

Phase 214a qualifies existing behavior for composers and maintainers. Preserve project formats, host permissions and release defaults. Record uncovered defects for focused fixes.
