# Phase 85 — Transfer library items and manage shared definitions

## Context

Phase 84 supplies independent user drafts. A library ID is scoped to a user store or one project. Selection, focus and persistence are separate.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx and SoundObjectLibraryPanel.tsx, the corresponding Score, Orchestra, Mixer and UDO context menus and main/unified-library/library-transfer-service.ts. Compare the existing macOS Electron 3.0.0-beta.7 dark captures at de8c8f6660cfb, 1200×768 at 100% and 900×650 at 120% on 2× displays. Check pasted selection and the linked or independent choice.

## Decisions

Carry a typed detached copy or a live project definition reference. Validate the destination, identity and source revision at dispatch, including delayed menu, prompt and drop completions. Reuse existing insertions and typed inverses where possible. Rekey copies and preserve shared definition links only on explicit request. Reject unsupported references or unresolved dependencies before publishing. User-to-user moves are atomic SQLite edits. A destructive transfer across independently committed stores cannot assume a single transaction. Preserve originals across failed publication and disallow unsafe cuts.

## Risks / Trade-offs

Keep text editor paste separate from resource transfers. A stale operating-system drag, uncommitted library draft or changed destination cannot overrule current state. Keep linked references across undo, save and load. Never execute transferred code on insertion.

## Constitution and license review

Original work in existing GPL-3.0-or-later scopes. Preserve the Blue data MIT notice. No external dependencies, assets or distribution changes.
