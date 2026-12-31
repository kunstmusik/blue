## Context

A composer needs to author the sparse scene grid already preserved by XML. Follow `specs/125-clips-scene-authoring/spec.md`.

## Goals / Non-Goals

Create, update, reorder, duplicate and delete scenes. Edit launch defaults, toggle empty and Stop cells and create, rename, recolor, duplicate and clear clips. Edit GenericScore text. Preserve authored IDs on moves and undo, allocate fresh IDs for copies and validate occupancy before replacement. Keep library storage, unrelated editors and the native engine protocol unchanged.

## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `afeaa6529`, especially ClipBin.tsx and clip-commands.ts. Compare Electron and GPUI screenshots at 1200×768 at 100% and 900×650 at 120% zoom. Check focus, overflow and cancelled actions.

## Decisions

Use Track order and stable scene and bin identities, keep selection and drafts local and publish one command through ProjectHistory. Adding a Track uses the existing Score operation. Use Score editors and explicit transfers for other payload editing. Keep launching separate.

## Risks / Trade-offs

A stale cell could overwrite new material. Validate the document, revision, owner and occupant before replacing it and retain undo through stable identities.

## Constitution and license review

Original Rust and GPUI work within existing GPL-3.0-or-later scopes. Electron and MIT @blue/data serve as behavioral references. No new dependencies, assets, notices or distribution changes. Preserve separate Cargo builds and typed project history.
