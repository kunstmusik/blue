# Register workbench panels

## Why

Opening a panel should find the existing editor and draft in this project even after the tab moves or closes. The old shell offers only Output and dock visibility commands.

## What Changes

- Timeline owner — Measure render and observer counts in `workbench/timeline.rs` for unrelated notifications, playback, selection and drag.
- Panel owner — Implement registry, focus, availability, close, recovery and identity tests in `workbench.rs` and `workbench/{registry,locations}.rs`.
- Menu owner — Add Window groups and supported shortcuts in `menus.rs` and `main.rs`. Exercise nested menus, compact layouts and real dispatch from an editor.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Register workbench panels.

## Impact

Desktop UI only. Existing XML, engine and project history contracts remain in force.
