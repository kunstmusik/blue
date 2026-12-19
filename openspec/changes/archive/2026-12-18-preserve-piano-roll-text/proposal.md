# Phase 36.1 preserving piano roll text

## Why

Editing the last number in a template can silently concatenate Csound tokens. The single-line controls and their paste handlers drop tabs or line breaks. The document also refuses unrelated edits to fields with historical names that would be invalid as new names.

## What Changes

Preserve significant whitespace in the shared and per-note templates, instrument ID and field names. Keep the existing layout, keyboard flow, focus and history. Apply current naming rules to new and renamed fields without rewriting loaded names. No new field syntax, XML migration, wire operation or UI commands.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` owns validation, atomic updates and history for the placed roll.
- `desktop-workbench` owns controls, pending input, cancellation and selection.

## Impact

Extend the existing Rust operations, JS contract and GPUI editor. Keep one portable implementation for native and WASM. No new XML elements or host permissions.
