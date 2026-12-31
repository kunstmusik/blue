## Context

A composer needs to reuse existing library or Score material and arrange a finite passage from a scene. Follow `specs/128-library-grid-transfers/spec.md`.

## Goals / Non-Goals

Transfer eligible library SoundObjects and root Track placements to bins, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject conflicts before publication. Keep library storage, unrelated editors and the native engine protocol unchanged.

## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` at `afeaa6529`, especially clip-transfers.ts and Score drop feedback. Compare Electron and GPUI screenshots at 1200×768 at 100% and 900×650 at 120% zoom. Check focus, overflow and cancelled actions.

## Decisions

Resolve the source and target at commit. Use independent copies with new identities and one atomic history entry per transfer. Preserve intentional references and isolate SQLite writes. Cancel stale drags and previews on replacement.

## Risks / Trade-offs

A stale cell could overwrite new material. Validate the document, revision, owner and occupant before replacing it and retain undo through stable identities.

## Constitution and license review

Original Rust and GPUI work within existing GPL-3.0-or-later scopes. Electron and MIT @blue/data serve as behavioral references. No new dependencies, assets, notices or distribution changes. Preserve separate Cargo builds and typed project history.
