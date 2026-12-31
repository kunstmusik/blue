## Context

Electron at `8c5fb47b6`, under `packages/blue-app/src/renderer/components/workbench/panels/score/`, supplies the behavioral reference. Compare the running app with the score capture in `docs/manual/images/score-timeline.png` at 100% dark theme and the colors in `renderer/styles/index.css`. See `layer-groups/ScoreTimeCanvasContextMenus.tsx`, `ScoreTimeCanvas.tsx` and `score-clipboard-utils.ts`.

## Goals / Non-Goals

Create, duplicate and delete individual GenericScore placements in supported sound layers. Preserve document identities, neighboring objects and XML order. Reconcile selection, generated score and editors after each change.

## Decisions

Use the document index for layer and placement IDs. Splice placement data and identities together. Reinstate removed keys on undo and allocate new keys for new content. Reconcile the selected draft and reveal the score editor when the first phrase is created.

Use Electron's preceding grid position for creation, including meter and project clock grids. Keep nearest snapping for movement. Duplication performs one layer-local copy at the original's end. The context menu highlights its target while open and keeps the previous editor intact until a command changes the selection. Pause playback follow while the menu is open and dismiss it on a viewport change.

The document excludes layers that lack space for the canonical GenericScore XML within the reader's depth limit. Desktop file publication and WASM export check the serialized XML against reader budgets. This adds parsing work at publication and keeps it outside the gesture and history paths. A failed save leaves changes undoable.

## Risks / Trade-offs

Reject unsupported containers and unresolved edits before mutation. Preserve audio interleaving wherever mixed layers are supported. Keep shortcuts scoped to the score so editing text does not delete a placement. Multi-selection and container duplication are separate work.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
