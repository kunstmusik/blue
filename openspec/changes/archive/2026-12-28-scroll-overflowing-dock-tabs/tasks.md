## 1. Dock presentation

- [x] 1.1 Share the tab renderer across main and floating groups, preserve the dock toolbar and support dragging to the final position without reserving blank space.
- [x] 1.2 Add directional overflow hints, bounded scrolling, wheel and trackpad input, keyboard and selection reveal.
- [x] 1.3 Test constrained groups, scrolling and focus, changes in width and membership, and existing commands.

## Delivery

- [x] 2.1 Checks — Run focused interaction tests, `pnpm rust:ui:verify`, `pnpm spec:check` and whitespace checks.
- [x] 2.2 Licensing — Confirm existing GPUI dependencies and notices and no new runtime requirements.
- [x] 2.3 Review — Obtain independent adversarial review of integration and resolve findings.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched screenshots of Electron and GPUI, plus a constrained strip before and after reveal.
