## Implementation

- [x] 1.1 Reproduce the hidden label with zoom and repeated activation in apps/blue/src/workbench/dock_strip/tests.rs. Check manual scrolling on redraw.
- [x] 1.2 Update the workbench pane and dock_strip overflow owner to reveal only on selection, scale or activation changes.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Verify main and floating cases.
- [x] 2.2 Licensing — Check the diff against the existing GPL scope, dependencies and notices.
- [x] 2.3 Review — Independently review the integrated changes, including Node and helper responsibilities, resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Record outcomes and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 2.5 Visual — Compare matched screenshots of Electron and GPUI for baseline styling and record the differences. Verify native GPUI at 300% against the reported failure.
