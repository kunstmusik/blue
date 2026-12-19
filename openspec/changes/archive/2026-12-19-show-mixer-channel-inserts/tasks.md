# Phase 53 tasks

## 1. Implementation

- [x] 1.1 Install a Mixer panel in the existing GPUI registry and Window menu with Shift+F5. Retain one instance per editable project across close and dock changes.
- [x] 1.2 Use `workbench/mixer` to show channel groups, fixed Master, levels, current mute and solo state, output, activation and both insert lists. Address selections by stable keys.
- [x] 1.3 Expose bounded moves, bypass and confirmed removal through history. Exercise undo, redo, cancellation, pending drafts, stale callbacks and constrained geometry.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test`, locked format, build, Clippy with and without zoom-probe and offline engine checks. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify source and notice boundaries.
- [x] 2.3 Review — Adversarially review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record checks and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI at normal and constrained sizes and zoom. Record differences.
