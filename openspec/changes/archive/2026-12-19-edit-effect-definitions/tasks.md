# Phase 56 tasks

## 1. Implementation

- [x] 1.1 Open Edit Effect Definition on a real project insert from the Mixer menu. Match the Electron dialog, name, input and output counts, style, tab strip, code preview and comments. Display existing UDOs read-only until shared UDO authoring.
- [x] 1.2 Stage shared BSB interaction and interface design in an isolated draft. Check target, project, revision and presentation. Commit accepted changes once and discard cancelled and stale submissions.
- [x] 1.3 Exercise definition and knob changes, layout design, duplicate names, invalid text or ports, undo/redo, save and reopen, cancellation and playback invalidation.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test`, locked format, build, Clippy with and without zoom-probe and offline engine checks. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify source and notice boundaries.
- [x] 2.3 Review — Adversarially review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI at normal and constrained sizes and zoom. Record differences.
