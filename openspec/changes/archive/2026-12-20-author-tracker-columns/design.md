## Context

Tracker has a grid but lacks the track column editor.

## Goals / Non-Goals

Provide track column creation, selection, configuration, ordering and deletion with validated history edits. Verify cancellation, track rows, generated score, undo, redo and canonical reopen.

## Electron UI reference

At 4f3e0ebe9 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/TrackerScoreObjectEditor.tsx, tracker-editor-utils.ts and the keyboard tests. The Phase 117 macOS 2× Electron screenshots at 1200×768 and 100% zoom and 900×650 and 120% show a compact header, keyboard controls and a tabular grid. Keep the dark panel hierarchy, focus behavior and access at constrained sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Column edit — When a valid column change is applied, the track and affected row cells update atomically and undo restores both.

Invalid content — When a change conflicts with existing data or a draft is cancelled, no partial change reaches the project.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
