# Edit placed score object properties

## Why

The score can move phrases but still requires a trip to XML for a precise authored start, repeat point or group name. Composers need to edit both a phrase and its enclosing PolyObject without losing the nested timeline.

## What Changes

- Expose revision-bound properties and edits for placed GenericScore and PolyObject items with reversible timing, name, color and behavior.
- Use an Electron-style properties dock and keep the selected placement separate from text buffer and clipboard ownership.
- Prove nested workflows with live model comparisons, canonical reload, undo and generated events.

## Capabilities

### Modified Capabilities

- `project-editing` adds portable object property edits.
- `desktop-workbench` adds the properties inspector and nested navigation behavior.

## Impact

Existing XML, engine contracts, release defaults and other object families keep their current owners. The processor editor, reparenting across open score surfaces and new layer topology remain separate.
