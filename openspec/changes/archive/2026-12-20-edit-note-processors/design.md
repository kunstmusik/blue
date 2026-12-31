## Context

Change note processing without editing XML, preserving the processor order that determines the generated notes.

## Goals / Non-Goals

Support ordered chain editing, field validation and structural changes on eligible targets. Provide an Electron-style dialog with explicit Save and Cancel. Exercise cancellation, stale targets and reversible history. Verify generated notes, native and WASM operations and XML reload. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/note-processors/NoteProcessorChainDialog.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. At both sizes captures of a two-phrase score show the Root breadcrumb chevron opening Edit Note Processors. The centered modal groups Add, ordering, clipboard, Clear and preset commands above the chain with Cancel and Save below.

## Decisions

Use document-scoped targets for Score, layers and objects where eligible. Keep independent modal drafts until Save and apply a typed operation only against the captured revision. Preserve embedded tunings, private text and named presets. No new script service or implied execution.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
