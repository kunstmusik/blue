## Why

The review through 0fd4dfe00 identified destructive ownership errors, stale playback and coverage gaps in the Rust desktop. A composer must be able to alternate clients, edit a project and hear the committed revision safely.

## What Changes

Correct profile separation, example updates, library exchanges, mixer ownership, live playback, render and child lifetimes, media repair and workbench interactions. Restore independent library checks.

## Capabilities

### Modified Capabilities

- desktop-workbench: add regression contracts for cross-client and live editing workflows.

## Impact

GPUI, blue-data, blue-host and verification tooling. Preserve Electron as the release default, shared SQLite and project XML.
