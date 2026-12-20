# Phase 67 — Layer automation menu

## Why

Composers need to discover and assign parameters at the Score row where they will edit them. Phase 66 supplies the portable catalog and assignment commands. Phase 67 makes them reachable in GPUI.

## What Changes

- Add the layer-header Automation (A) chooser to eligible SoundObject and Track rows, using the catalog's target grouping and ownership.
- Support assign, move from another row, remove, Clear All, and Cleanup Missing. Show and cycle the selected line and edit its color on rows tall enough for those controls.
- Apply edits through project history. A compilation-affecting edit invalidates stale playback preparation for explicit replay. Phase 73 owns changes to an active engine run.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Add the Score row target chooser and selected-line header.

## Impact

GPUI timeline headers, popups, and project command dispatch gain an entry point into the existing Phase 66 contract. Project compatibility follows that contract. The plan calls for original GPUI code and uses Electron behavior and captures as references. No new dependencies or distributed assets are planned.
