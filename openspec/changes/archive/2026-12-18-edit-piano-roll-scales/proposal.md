# Phase 33 piano roll scales

## Why

The scale row is read-only. Composers need to load an authored Scala tuning or return one roll to 12TET without rewriting the notes.

## What Changes

Support the scale chooser, .scl import, right-click reset and replay. Keep independent MIDI input tuning, per-note editing and the field list out of this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` owns validation, atomic updates and history for the placed roll.
- `desktop-workbench` owns controls, pending input, cancellation and selection.

## Impact

Extend the existing Rust operations, JS contract and GPUI editor. Keep one portable implementation for native and WASM. No new XML elements or host permissions.
