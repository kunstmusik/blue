## 1. Completion

- [ ] 1.1 Complete the installed opcodes with generated information and the bundled fallback.
- [ ] 1.2 Complete the widget keys of the owning instrument or effect.

## 2. Manual help

- [ ] 2.1 Read and reduce a manual page with limits, from `https:` and `file:` addresses.
- [ ] 2.2 Show it in the editor's help with the generated fallback and the memory cache.
- [ ] 2.3 Add the setting that turns manual requests off.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the completion list and the opcode help.
- [ ] 3.3 Licensing — Confirm that no manual text, package, asset or C++ source was added.
- [ ] 3.4 Review — Obtain an independent adversarial review that includes the network request, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the Csound editor and manual rows in `openspec/electron-parity.md`.
