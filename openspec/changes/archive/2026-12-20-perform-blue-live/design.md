## Context

Blue Live needs its own editable space and an explicit route to the managed project performance.

## Goals / Non-Goals

Register the Blue Live editor with project-owned selection and history. Author and trigger supported Live cells with tempo, sets and repeat controls and preserve other object types. Check save and reopen, undo and redo, stale triggers, panic, stop and performed audio. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/BlueLivePanel.tsx` at `c06d9b348`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The center tab has Live Space and Live Code above Tempo, Repeat every, Repeat, Trigger Selected and Trigger. A narrow Saved Sets column and row headers border a dark navy grid. Disabled controls explain the need for project audio.

## Decisions

Keep canonical Live data in the document. Submit immutable note batches to the powered Player and avoid running arbitrary text. Separate authoring from active transient voices and saved-set selection.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust within the existing GPL-3.0-or-later app scope. No new Node, build-tool or packaging requirements. No new runtime dependencies. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
