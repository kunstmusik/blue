## 1. Implementation

- [x] 1.1 Check Electron's live-mixer-reconciliation and the native engine contract. Qualify the startup plan while retaining ordinary playback.
- [x] 1.2 Reserve the initially empty Master post-effect site for a qualified stereo mix. Insert a compatible gain effect, bypass or remove it, and hear the committed chain without a restart.
- [x] 1.3 Ensure stale revisions, undo, redo, cancellation and failure use the right project and owner.
- [x] 1.4 Use the same sustained test tone to measure dry, attenuated and restored output. Exercise a rejected insert and subsequent recovery.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:verify`, the applicable real engine tests, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify scope, provenance, dependencies and notices.
- [x] 2.3 Review — Request independent adversarial review, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
