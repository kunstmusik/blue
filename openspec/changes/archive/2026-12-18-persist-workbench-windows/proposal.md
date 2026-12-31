# Remember workbench layouts across launches

## Why

A musician should be able to restart Blue and recover the same panels and windows without modifying the open composition. Reset Windows needs a reliable way back when displays or working arrangements change.

## What Changes

- Storage owner — Implement bounded versioned preference I/O, shutdown and publication tests in `workbench/preferences/storage.rs`.
- Layout owner — Convert between Kit dock trees and checked stable data, retaining existing pane entities, in `workbench/preferences/tree.rs`.
- Frame owner — Reopen detached groups with safe window bounds in `workbench/frames.rs` and its modules.
- Workbench owner — Integrate startup, changes and reset, enforce validation and verify multiple frames across a restart in `workbench/preferences.rs` and tests.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Remember workbench layouts across launches.

## Impact

Desktop UI only. Existing XML, engine and project history contracts remain in force.
