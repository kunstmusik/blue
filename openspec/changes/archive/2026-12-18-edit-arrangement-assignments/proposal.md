# Edit arrangement assignments through the project document

## Why

The existing instrument body editor has stable targets, but composers cannot author or reorganize the arrangement. Expose safe operations to native and WASM consumers before building the desktop controls.

## What Changes

- Model owner — Add validated assignment operations, dependency checks and key lifecycle under `rust/crates/blue-data/src/project/instrument` and `editing/identity.rs`. Test undo, redo and rejection on native projects.
- Integration owner — Extend `project/editing.rs`, `project/operation.rs`, the façade and desktop history for the typed changes and atomic GenericInstrument fields.
- Bindings owner — Exercise strict WASM and JS entry points under `rust/crates/blue-data-wasm`, `rust/js` and `rust/parity`, including live XML, reload and CSD differentials through the native example and both WASM targets.

## Capabilities

### Modified Capabilities

- `project-editing` — Edit arrangement assignments through the project document.

## Impact

Portable project model, native and WASM callers and desktop history. No schema, engine protocol or dependency changes.
