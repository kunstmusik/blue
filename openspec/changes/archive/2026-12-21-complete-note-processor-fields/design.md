## Context

Chain editing needs a check against each Electron family and its retained data.

## Goals / Non-Goals

Make processor parameter and preset workflows available for every supported family, with a focused code editor for Python and visible tuning details. Exercise preset import and save, cancellation, undo, invalid fields, reopening and protected drafts.

## Electron UI reference

At c96952459 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/note-processors/NoteProcessorChainEditor.tsx, NoteProcessorChainDialog.tsx and NoteProcessorCodeModal.tsx. The matched macOS 2× screenshots from Phase 120 at 1200×768 (100% zoom) and 900×650 (120%) show a centered editor with a vertically ordered chain, Add and clipboard commands, preset import and Save As, Cancel and Save. Compare field labels, Python code and tuning behavior in the same dark theme.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Detached preset — When a user imports a named chain, the processors append as independent rows and the stored template remains unchanged.

Pending edits — When a processor field is invalid or composing, no partial preset or chain is published.

Python source — When the user edits or cancels a nested code draft, only accepted source enters the pending chain.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
