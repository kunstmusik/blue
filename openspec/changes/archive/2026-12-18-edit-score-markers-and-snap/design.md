## Context

Electron at `8c5fb47b6`, under `packages/blue-app/src/renderer/components/workbench/panels/score/`, supplies the behavioral reference. Compare the running app with the score capture in `docs/manual/images/score-timeline.png` at 100% dark theme and the colors in `renderer/styles/index.css`. See `MarkersBar.tsx`, `ColumnHeader.tsx`, `ScoreToolbar.tsx` and `snap-grid-utils.ts`.

## Goals / Non-Goals

Edit marker position, name and membership, marker row visibility and snap settings. Use the desktop project history and expose validated edits in native Rust and WASM.

## Decisions

Use a document and revision plus authored source index for marker edits. Preserve typed time on undo. Timeline owns a single preview, commits once and drops it on cancellation. Apply grid changes as history entries, then read the transport snapshot again.

## Risks / Trade-offs

Two equal labels and unresolvable markers can coexist. Preserve original indices in the projection and reject stale callbacks. Keep marker editing on the project ruler. A nested timeline has a different origin.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
