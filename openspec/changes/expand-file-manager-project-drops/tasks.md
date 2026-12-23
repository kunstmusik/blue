## 1. Electron parity

- [ ] 1.1 Drop one audio file on a Track layer with ghost, snapping and staged import.
- [ ] 1.2 Drop one audio file on a Clips bin.
- [ ] 1.3 Assign a library instrument to a Track through one history operation.

## 2. Beyond Electron

- [ ] 2.1 Drop instrument, UDO, sound object and effect files on their lists.
- [ ] 2.2 Open a dropped `.blue` file in a new window.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the drop feedback.
- [ ] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and the File Manager and Track rows in `openspec/electron-parity.md`.
