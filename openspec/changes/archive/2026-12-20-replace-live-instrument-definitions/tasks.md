## 1. Implementation

- [x] 1.1 Check Electron's live-orchestra-publication and the native engine contract. Qualify the startup plan while retaining ordinary playback.
- [x] 1.2 Replace an eligible GenericInstrument definition in a fixed score. Existing notes retain their definition and subsequent notes use the replacement.
- [x] 1.3 Ensure stale revisions, undo, redo, cancellation and failure use the right project and owner.
- [x] 1.4 Measure consecutive notes across the change and rollback. Invalid source cannot replace the audible revision.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, the applicable real engine tests, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
