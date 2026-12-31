## Implementation

- [x] 1.1 Share scroll-aware row hit testing and indicators while preserving existing drag ownership.
- [x] 1.2 Carry validated boundaries through history and support keyboard before-placement.
- [x] 1.3 Exercise both edges, selection, zoom, focus, rejection, Undo and Redo alongside existing move tests. Include the scrolled fourth row, stale hover after Undo, named menu, changed clipboard and shifted preview.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm no new dependencies or distribution obligations.
- [x] 2.3 Review — Independently review integrated tests, stale targets and history, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots, including constrained and zoomed chains.
