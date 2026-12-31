## 1. Establish the baseline

- [x] 1.1 Desktop owner records running Electron captures and observations in design.md before implementation. Reproduce the missing UDO route on a saved library effect and reconcile the integrated 254c sources.

## 2. Implement and verify

- [x] 2.1 Model owner extends resource.rs and resource/editing.rs. In rust/crates/blue-data/tests/library_instruments_effects.rs cover duplicate rows, empty lists, independent owners, private-only and combined edits, optional root code, invalid ports, stale and repeated targets and foreign knobs. Check canonical reload, port retention, significant text, IDs, bindings, automation and unchanged source. Rerun 254a and 254c regressions.
- [x] 2.2 Desktop owner extends library_item/{draft,editor_view,publish}.rs and their private editor modules. Activate a saved effect through the Libraries panel on a disposable profile and reach the UDO tab. Verify Code, UDO, Comments order, empty state, effect-local completion, focus, local undo and redo, same-name parking and obsolete callbacks. Distinguish panel activation from direct editor setup.
- [x] 2.3 Desktop owner exercises library_item/editing_tests/private_opcodes with native SQLite. Check combined save and reopen, one revision, unchanged sibling and project, private-only conflict, Cancel, explicit reload and Discard. Recheck existing no-op and uncertain-write safeguards.
- [x] 2.4 Verification owner exercises typed pre/post insertion in library_instruments_effects.rs. Check separate bodies and IDs, undo and redo, stable XML after reload and both generated CSD call sites. Record typed setup separately from UI actions and leave knob and audio acceptance to later slices.

## Delivery

- [x] 3.1 Checks — Run focused model tests and `pnpm rust:ui:test`, then `pnpm rust:libraries:test`, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 3.2 Licensing — Recheck original fixture provenance, scope, dependencies, notices and packaging against design.
- [x] 3.3 Review — Independently challenge target ownership, implicit port changes, stale and conflicting saves, project leakage, instrument regressions, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with results, limits and follow-ups.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots at the same viewport, display scale, zoom, theme and state. Record control order, geometry, typography, colors, focus, disabled states, differences and unverified platforms.
