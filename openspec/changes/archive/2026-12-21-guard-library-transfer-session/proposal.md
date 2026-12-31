## Why

A library copy could finish after reopening the store at the same SQLite revision. The structured library tests also needed to distinguish compiled project exchange from the separate desktop WAV render.

## What Changes

- Discard completed reads from an earlier store session.
- Verify Electron re-save and return to Rust with both score parts, and recall contrasting presets after Electron reload.

## Capabilities

### Modified Capabilities

- `desktop-workbench`: Scope copy and prefetch results to the active library session and specify separate exchange and offline audio checks.

## Impact

The GPUI Libraries panel and its worker completion, the existing SQLite exchange test, and one Rust-canonical test fixture.
