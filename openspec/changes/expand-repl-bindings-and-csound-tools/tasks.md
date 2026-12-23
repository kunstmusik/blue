## 1. Consoles

- [ ] 1.1 Build the binding data from the committed document and compare it with Electron.
- [ ] 1.2 Provide the bindings to JavaScript, Python and Clojure consoles as data.

## 2. Csound editor

- [ ] 2.1 Open the manual page of the opcode at the caret.
- [ ] 2.2 Add the Blue variables, opcodes and Blue opcodes menus.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in console tests that this Mac supports.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the editor context menu.
- [ ] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the console, editor and manual rows in `openspec/electron-parity.md`.
