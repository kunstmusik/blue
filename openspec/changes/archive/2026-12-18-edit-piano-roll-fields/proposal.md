# Phase 34 piano roll field definitions

## Why

Composers need to define custom note parameters before editing their values in a lane. A name, range or type change can silently rewrite several notes if it is handled as an ordinary form field.

## What Changes

Add the Additional Fields table to Properties. Expose the typed definitions in their saved order, add, rename, edit type and limits, change defaults and remove. Support reordering through the document API. Leave per-note editing and the field lane to Phase 35.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` owns validation, atomic updates and history for the placed roll.
- `desktop-workbench` owns controls, pending input, cancellation and selection.

## Impact

Extend the existing Rust operations, JS contract and GPUI editor. Keep one portable implementation for native and WASM. No new XML elements or host permissions.
