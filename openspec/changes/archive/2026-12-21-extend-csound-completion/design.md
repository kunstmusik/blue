## Context

Local UDO names alone cannot explain a signature or insert saved source.

## Goals / Non-Goals

Extend scoped editor completion, show contextual help and offer saved snippet insertion without losing local undo. Check lexical context, stale targets, multiline replacement, composition and keyboard use. Keep catalog provenance explicit.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-evaluation.ts, GlobalOrchestraPanel.tsx, GlobalScorePanel.tsx and blue-live/LiveCodeTab.tsx at 1884a4ee0. Compare keyboard behavior and dark macOS screenshots of code in the dock at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Record differences in editor presentation, snippet selection and evaluation feedback.

## Decisions

Use existing editor services and the read-only repository path. Keep builtin catalog import, manual licensing and repository migration independent.

## Risks / Trade-offs

Help — When a focused Csound editor requests help for a visible declaration, the editor can show scoped signature information without applying the draft.

Insert — When the user selects a saved snippet for a current selection, only the active draft changes and local undo restores it.

Changed target — When the selected source or frame changed before insertion, a delayed reply leaves the replacement editor untouched.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
