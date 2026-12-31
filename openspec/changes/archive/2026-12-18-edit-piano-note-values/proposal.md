# Phase 35 piano roll note fields and template overrides

## Why

A roll can define custom fields, but the composer still needs to edit individual values and override the template of one note. The Notes toolbar and lower editor must follow the exact same note selection as the grid.

## What Changes

Replace the static template label with the Override control and an editable note template for a single selected note. Add the field selector and value lane, single and group vertical drags, and the modified note gesture. Publish changes through the same document, history and save path as the grid. Leave snap and ruler controls to Phase 36. Keep audition a separate playback decision.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` owns validation, atomic updates and history for the placed roll.
- `desktop-workbench` owns controls, pending input, cancellation and selection.

## Impact

Extend the existing Rust operations, JS contract and GPUI editor. Keep one portable implementation for native and WASM. No new XML elements or host permissions.
