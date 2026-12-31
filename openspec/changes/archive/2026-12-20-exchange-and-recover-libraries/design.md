# Phase 86 — Exchange and recover user libraries

## Context

Use the shared storage protocol from Phase 82, detached drafts and current revision checks. Reference the Electron implementation for legacy files, recovery and confirmation order.

## Electron UI reference

Review packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx, components/libraries/LibraryItemEditorPanel.tsx and main/unified-library/import-export-service.ts. Use the macOS 3.0.0-beta.7 dark captures at de8c8f6660cfb and current startup source. Compare conflict, import review, export and damaged store at 1200×768 at 100% and 900×650 at 120% with 2× backing.

## Decisions

Reuse existing host services and sidecar state. Keep review and application tied to a specific profile, source and revision. Validate before commit. Require explicit confirmation before overwriting, restoring or starting fresh. Preserve damaged files and backups. Keep managed files separate from export destinations. Do not implicitly execute imported code. Leave the user’s draft accessible after a conflict or failed write. Isolate native file pickers from portable data.

## Risks / Trade-offs

Multiple windows can change storage during review. Never automatically retry an ambiguous write. Keep the original on cancellation or interrupted writes. Do not recover into a profile still in use by another cooperating process or overwrite a newer schema.

## Constitution and license review

Original Rust and helper wiring under existing GPL-3.0-or-later scopes. Reuse Electron services and retain existing notices. Check distribution inventory if the helper graph changes.
