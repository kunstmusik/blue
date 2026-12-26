## Why

An active floating editor can dispatch a command to the wrong project or lose its draft on restore.

## What Changes

Extend apps/blue-gpui/src/workbench/docking_test.rs with two project windows and the 212a panel matrix.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Floating command ownership.

## Impact

Phase 212b qualifies existing behavior for composers and maintainers. Preserve project formats, host permissions and release defaults. Record uncovered defects for focused fixes.
