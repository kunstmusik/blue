# Edit pattern rows and dimensions

## Why

A composer can edit an existing pattern but cannot yet build its row arrangement, adjust the meter or recover notes after resizing.

## What Changes

- Add, remove and move whole rows. Preserve the selected surviving row without comparing names or values.
- Allow beats and subdivisions from 1 to 64 and preserve out-of-range historical values until an explicit edit.
- Match the TypeScript resize semantics and retain the exact previous data for Undo.

## Capabilities

### Modified Capabilities

- `project-editing` — Extend pattern grid edits with reversible row and dimension operations and per-target parity tests.
- `desktop-workbench` — Expose the reference row commands and timing controls within the existing editor.

## Impact

Affects the portable project, bindings, GPUI grid and focused parity fixtures. Existing XML, licenses and runtime permissions remain unchanged.
