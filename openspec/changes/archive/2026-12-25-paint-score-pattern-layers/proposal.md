## Why

Pattern Layer Group steps need direct editing on the shared Score ruler. The PatternObject editor addresses a different format.

## What Changes

Phase 201a. Draw a bounded grid, paint or erase one row per gesture and edit group step duration. Keep the source object and row identity intact.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Draw a bounded grid, paint or erase one row per gesture and edit group step duration.
- `project-editing` — Reversible pattern layer cell batches and step length.

## Impact

GPUI Score, interaction tests, portable operations, WASM wrappers and live comparison fixtures. Preserve the existing XML format, project permissions and release defaults.
