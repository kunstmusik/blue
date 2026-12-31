# Phase 36 piano roll snap and ruler controls

## Why

The roll already carries its own snap and ruler settings. Composers need to change them in Notes and see what will snap without changing the project grid.

## What Changes

Replace the read-only snap label with a split button and the local Alt+S shortcut. Add the Ruler dialog and draw the primary and optional secondary local rows using local or global formats. Keep the existing global controls independent. Preview-score generation, editor magnification and note audition are separate work.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` owns validation, atomic updates and history for the placed roll.
- `desktop-workbench` owns controls, pending input, cancellation and selection.

## Impact

Extend the existing Rust operations, JS contract and GPUI editor. Keep one portable implementation for native and WASM. No new XML elements or host permissions.
