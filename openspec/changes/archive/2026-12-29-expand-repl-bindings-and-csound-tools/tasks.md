## 1. Consoles

- [x] 1.1 Build the binding data from the committed document and compare it with Electron.
- [x] 1.2 Provide the bindings to JavaScript, Python and Clojure consoles as data.

## 2. Csound editor

- [x] 2.1 Add the Blue variables and Blue opcodes menus.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in console tests that this Mac supports.
- [x] 3.2 Visual — Compare matched Electron and GPUI captures of the editor context menu. See [the Linux Live Code comparison](../../../specs/desktop-workbench/evidence.md#phase-349-live-code-menus).
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the console and editor rows in `openspec/electron-parity.md`.
