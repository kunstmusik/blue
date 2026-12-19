# Phase 46 tasks

## 1. Implementation

- [x] 1.1 Extend reversible instrument drafts to include BlueSynthBuilder code, always-on code, globals and comments. Preserve Generic editing, existing assignments, read-only UDO inspection and safe wire compatibility.
- [x] 1.2 Open Orchestra on an Interface, Code and UDO tab set. Lay out authored widgets with their additional chrome, provide scrolling and handle nested knob gestures through project history.
- [x] 1.3 Check real and synthetic projects for bounds, hit testing, cancellation, stale targets, undo, redo, reload and a changed offline render.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, JS tests, `pnpm rust:ui:test`, desktop locked build, fmt and Clippy and the ignored offline engine check. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance, dependencies and notices.
- [x] 2.3 Review — Independently review the integrated work, resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures, zoom and constrained geometry. Record differences.
