## 1. Windows

- [x] 1.1 Show a title bar in every window that reports client decorations.
- [x] 1.2 Remove the menu row from floated panels and keep their shortcuts.
- [x] 1.3 Remove the two compiler warnings of the Linux build.
- [ ] 1.4 Resize a window from its sides and corners.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`, and compile the desktop for Linux where a toolchain is available.
- [ ] 2.2 Visual — Compare matched Electron and GPUI screenshots of a floated panel, and inspect the title bar on Linux.
- [x] 2.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 2.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 2.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the window rows in `openspec/electron-parity.md`.
