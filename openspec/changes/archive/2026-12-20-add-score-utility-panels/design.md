## Context

Score authors need to navigate markers, keep notes and inspect the current undo branch without leaving their project.

## Goals / Non-Goals

Open Markers, Scratch Pad and Undo History on demand in the properties dock and route commands to the owning project. Edit marker labels, position and time base through history. Support navigation and removal. Edit project Scratch Pad text and Word Wrap through history. Preserve pending edits across panel changes and save. Show newest history entries first with the current position, saved state and project Undo and Redo commands. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

`packages/blue-app/src/shared/workbench-menu.ts` and `packages/blue-app/src/renderer/components/workbench/panels/MarkersPanel.tsx`, `ScratchPadPanel.tsx` and `UndoHistoryPanel.tsx` place each in properties-main. Match the dark marker table, multiline text area with Word Wrap footer and compact history controls. Preserve access when the reference clips narrow panes. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Keep portable marker and scratch edits in the document model with native and WASM coverage. Derive history rows and controls from the owning session and reuse existing undo/redo coordination. Keep runtime history outside project XML. Use the native editor’s local typing undo and publish on blur or explicit settlement. Electron coalesces incremental writes instead. Show entry times in UTC with a visible suffix until local time formatting is available across hosts.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in existing license scopes. No new runtime, build or packaging dependencies, Node launches, helper services or assets. Existing notices apply.
