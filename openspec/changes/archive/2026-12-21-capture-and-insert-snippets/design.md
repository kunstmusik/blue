## Context

The desktop can insert into instrument bodies but lacks selected-text capture and additional destinations.

## Goals / Non-Goals

Capture selected code into a detached snippet draft and insert saved snippets in eligible project code editors. Verify exact text, insertion undo, cancel and stale source, selection and window rejection.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/code-repository/CodeRepositoryDialog.tsx and AddToCodeRepositoryDialog.tsx at 8e263df71, including selection-sensitive actions and migration failures. Capture screenshots offline at 1200×768 / 100% zoom and 900×650 / 120% zoom. Retain the native modal and guarded editor insertion.

## Decisions

Keep explicit Save in the repository and local editor undo for insertions. No execution, automatic publication or project history bypass.

## Risks / Trade-offs

Selected code — When an eligible selection is captured, its exact text seeds an unsaved draft and source content stays intact.

Changed destination — When the selected code, project or editor changes before insertion, the stale operation cannot replace the new selection.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
