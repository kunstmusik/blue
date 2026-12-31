## Context

Users need a safe path to import, export and recover repository content.

## Goals / Non-Goals

Support explicit XML import and export of saved code with revision checks and recoverable conflict diagnostics. Verify cancellation, preserving existing data on failure, conflict recovery, protected paths and legacy retry.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/code-repository/CodeRepositoryDialog.tsx and AddToCodeRepositoryDialog.tsx at 8e263df71, including selection-sensitive actions and migration failures. Capture screenshots offline at 1200×768 / 100% zoom and 900×650 / 120% zoom. Retain the native modal and guarded editor insertion.

## Decisions

Use a native picker, typed bounded codec and staged no-clobber export. Preserve drafts during retry and require confirmation to discard changes. Refuse destructive reset of corrupt, unsupported or active stores.

## Risks / Trade-offs

Stale import — When the repository changes during selection or confirmation, the stale replacement cannot overwrite the newer tree.

Export — When a user chooses a new XML path, saved content is exported without changing the repository.

## Constitution and license review

Original GPL-3.0-or-later implementation using existing SQLite and XML contracts. Use optional roxmltree (MIT OR Apache-2.0) and RustCrypto sha2 (MIT OR Apache-2.0), already used by the desktop dependency graph, for parsing and import provenance only. Verify crate metadata, both inventories and lockfiles. No new Node operations, services or packaged assets.
