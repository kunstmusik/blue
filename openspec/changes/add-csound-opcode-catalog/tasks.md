## 1. Engine and host

- [ ] 1.1 Add the opcode listing to the Csound probe with its capability, tests and README text.
- [ ] 1.2 Request and check the listing from Rust, with older engine and failure handling.

## 2. Table

- [ ] 2.1 Add the table of names, categories and page names with its source, terms, notice and check.

## 3. Csound editor

- [ ] 3.1 Scan in the background and keep the result until a path changes.
- [ ] 3.2 Add the Opcodes menu with groups, forms and the bundled fallback.
- [ ] 3.3 Open the manual page of the opcode at the caret and add the address setting.

## Delivery

- [ ] 4.1 Checks — Run the engine tests, `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`.
- [ ] 4.2 Visual — Compare matched Electron and GPUI captures of the editor context menu and the setting.
- [ ] 4.3 Licensing — Confirm the notices and packaging checks for the table.
- [ ] 4.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 4.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the editor and manual rows in `openspec/electron-parity.md`.
