## Context

The existing generated Score dialog cannot preview Python or Clojure notes.

## Goals / Non-Goals

Use current draft source and On Load settings without editing the project or starting audio. Cancel stale results on a competing draft, presentation change, selection or dismissal.

## Electron UI reference

At fbb2c1d8c compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/CodeBackedScoreObjectEditor.tsx and the existing Phase 119 capture of the script panel. Preserve the dark editor, language-specific Process on Load and Test header order and the read-only Generated Score presentation. Match the 1200×768 and 900×650 macOS layout at 2× and 100/120% zoom. Reuse the existing preview with explicit cancellation while running.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Pending draft — When the selected script has an uncommitted valid change, Test uses the change without publishing it to project history.

Late response — When the test target is no longer current, no preview appears for the new selection.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
