## Context

Keyboard note entry, octave and grid commands are missing from the Tracker editor.

## Goals / Non-Goals

Provide focused Tracker note entry, octave adjustment, navigation and shortcut controls using Electron behavior. Verify grid edits, focus escape, generated notes and playback against a controlled reference.

## Electron UI reference

At 4f3e0ebe9 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/TrackerScoreObjectEditor.tsx, tracker-editor-utils.ts and the keyboard tests. The Phase 117 macOS 2× Electron screenshots at 1200×768 and 100% zoom and 900×650 and 120% show a compact header, keyboard controls and a tabular grid. Keep the dark panel hierarchy, focus behavior and access at constrained sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Keyboard notes — When a note key is mapped in an eligible column, the editor writes the expected value with the selected octave.

Input isolation — When an ordinary text field has focus, grid commands do not consume its text.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
