## Context

Edit a Machine in its Score placement, including its private control lines, while preserving other placements and inactive content.

## Goals / Non-Goals

Create and edit Machine output, score, instrument and comments, retaining inactive data. Edit private automation without changing a sibling or project mixer binding. Verify XML reload, generated output and reversible history on native and WASM. Exercise desktop selection, validation and cancellation and compare the editor with Electron. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Matched captures of an Audio Machine with a single gain slider show Interface, Instrument, Automation, UDO and Comments tabs with settings and Test above private content. Score controls depend on the output mode.

## Decisions

Use a validated content projection for output, score source, private instrument, comment and automation. Bind by document, placement, revision and local parameter identity. Keep Machine automation separate from Score layer automation. Reuse compilation on explicit replay. Live instrument replacement, the full interface designer and UDO authoring require separate verification.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
