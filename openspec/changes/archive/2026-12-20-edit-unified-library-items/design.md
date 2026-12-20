# Phase 84 — Organize and edit user libraries

## Context

Phase 83 presents two distinct trees. Only items stored in the user SQLite library are editable in this change. Project operations follow separately.

## Electron UI reference

Use packages/blue-app/src/renderer/components/libraries/LibraryItemEditorPanel.tsx and LibraryEditorToolbar.tsx, workbench/panels/LibrariesPanel.tsx, stores/library-editor-store.ts and the unified-library repository. Compare the macOS dark 3.0.0-beta.7 captures at de8c8f6660cfb of the working application before editing the view. Check the toolbar and editor at 1200×768 at 100% and 900×650 at 120%, 2× backing scale. Use Save and Revert for Apply and Cancel.

## Decisions

Keep draft identity per node per workbench. Validate standalone payloads and check the node revision on save. Only confirmed success can advance the saved baseline. Reuse the shared editor controls where possible. Keep the original source and provide read-only standalone XML inspection where the dedicated project editor needs project context. Keep unsupported types read-only. Handle folder and item organization on the worker through the same repository. Guard panel and project closure against losing unsaved edits.

## Risks / Trade-offs

Selecting another item or refreshing after an external write must preserve a recoverable draft. A timeout can leave the outcome unknown. Do not replay a write automatically. Keep project history isolated.

## Constitution and license review

Original work within the existing GPL-3.0-or-later scopes and the same packaged helper. Preserve existing provenance and avoid new dependencies.
