## Context

Edit line definitions and points directly on the Score, retaining authored curves and explicit compiler limitations.

## Goals / Non-Goals

Enable eligible creation, reversible line definitions and point edits with native and WASM tests. Provide line selection, add and remove, properties and a graph with point editing and cancellation. Check detached and stale requests, save/reload, undo and redo, and document generation coverage. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/LineObjectEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. At both sizes, Electron captures of adjacent LineObject and ZakLineObject placements show line definitions on the left, a point count and editable graph on the right. ZakLineObjectEditor adds the channel and Zak space. The fixture uses a three-point curve with a peak one quarter along its span.

## Decisions

Reuse the typed SoundObject content command and previous placement identity. Preserve authored order, shared x coordinates and endpoint semantics. Keep point gestures local until validated release. No new executor. Keep unsupported generation diagnostic for Zak until tested independently against Electron.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
