## 1. Workbench

- [x] 1.1 Inspect the Electron slideout, styles and retained Mixer capture.
- [x] 1.2 Extend workbench/preferences.rs to validate and retain optional preview sizes by panel and edge. Check old layouts, invalid entries, reset and reopening.
- [x] 1.3 Update workbench/rail.rs, presentation.rs, preview_focus.rs and geometry/splitter.rs to resize only the preview and cancel stale gestures.
- [x] 1.4 Exercise a populated bottom dock, independent panel and side sizes, constraints, zoom, focus and competing actions through GPUI. Check unchanged project history and dirty state.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify no imported material or changed packaging and notice obligations.
- [x] 2.3 Review — Independently review integrated capture, persistence, cancellation and Node helper boundaries, resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record findings and outstanding checks in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare Electron and GPUI screenshots at matched theme, project, viewport, zoom, scale and preview state. Check controls, borders, layout and typography.
