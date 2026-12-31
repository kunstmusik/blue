## Context

Electron at `8c5fb47b6`, under `packages/blue-app/src/renderer/components/workbench/panels/score/`, supplies the behavioral reference. Compare the running app with the score capture in `docs/manual/images/score-timeline.png` at 100% dark theme and the colors in `renderer/styles/index.css`. See `layer-groups/ScoreTimeCanvas.tsx`, `score-time-canvas-geometry.ts` and `score-timeline-gesture-utils.ts`.

## Goals / Non-Goals

Move a single GenericScore within its layer and resize it from either edge. Keep the drag transient until release. Project new bounds, update playback and undo as one edit.

## Decisions

Identify the placed score by document key and revision. Keep authored start and duration for exact undo. Use local beat coordinates for nested layers. Timeline owns transient pointer state. History invalidates generated playback and refreshes the projection after publication.

## Risks / Trade-offs

Preserve existing clips and definitions. Reject invalid spans, unsupported placements and detached drafts. A lost pointer, focus change, stale revision or changed scale invalidates the drag. Limit this phase to horizontal moves and single-object edge edits.

## Constitution and license review

Retain one canonical document, reversible history, host-owned I/O and explicit execution. Original code and Blue reference behavior stay in the GPL-3.0-or-later scope with existing notices. No new dependencies, format migrations or runtime permissions.
