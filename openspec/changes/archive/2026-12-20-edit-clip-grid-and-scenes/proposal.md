## Why

A composer needs to author the sparse scene grid already preserved by XML.

## What Changes

Create, update, reorder, duplicate and delete scenes. Edit launch defaults, toggle empty and Stop cells and create, rename, recolor, duplicate and clear clips. Edit GenericScore text. Preserve authored IDs on moves and undo, allocate fresh IDs for copies and validate occupancy before replacement.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` — Use Track order and stable scene and bin identities, keep selection and drafts local and publish one command through ProjectHistory.
- `desktop-workbench` — Clip grid authoring in the Clips panel.

## Impact

Phase 96 affects blue-data, the WASM and JavaScript adapters, GPUI and regression coverage. Preserve existing XML and Electron release defaults.
