# Phase 83 — Browse and inspect libraries

## Context

Phase 82 supplies a typed storage process and an independent Blue profile. Follow Electron’s current split between a user tree and project definitions. Keep the scope visible when previewing coincident names.

## Electron UI reference

Check packages/blue-app/src/renderer/components/workbench/panels/LibrariesPanel.tsx, SoundObjectLibraryPanel.tsx, the library item editor and shared/workbench-menu.ts against the macOS 3.0.0-beta.7 dark build at de8c8f6660cfb. Capture the running application before changing the corresponding views. At 2×, 1200×768 and 100% or 900×650 and 120%, compare the right dock, narrow filter strip, black tree, Dynamics folder and CaptureLevel selection, search results, empty search, floating views and focus. The Library Item editor opens centrally. Reserve write actions for Phase 84.

## Decisions

Bind unique pane identities per workbench, including F4 for Project SoundObjects. Opening the user tree requests the store on a worker. Keep blocking calls, hydration and retirement away from render. Coordinate one selected typed item and its owning project, sequence replies, preserve selection by ID where possible, and revoke old results across refresh or replacement. Check the store revision before and after paged reads and never combine revisions. Retain unsupported payloads in the store. Loading a preview must not execute code or change project, playback or history. Project definitions are read through a projection of the active document.

## Risks / Trade-offs

A second process may change the store between reads. Refresh stale results and expose failures and startup warnings. Read-only previews are the first step toward typed library editors. Do not promise insertion, linked edit propagation or recovery UI in this change.

## Constitution and license review

Original Rust in GPL-3.0-or-later scopes with existing MIT data provenance preserved. Use the Phase 82 helper without adding any dependency, copied artwork or bundled runtime.
