## 1. Project data

- [ ] 1.1 Create and link a channel for each instrument in Orchestra edits.
- [ ] 1.2 Move, rename and remove the channel with its instrument, with exact undo.
- [ ] 1.3 Remove a linked Track or Track group with its channels.

## 2. Desktop

- [ ] 2.1 Show the strip at once and remove the messages that refused these edits.
- [ ] 2.2 Open an effect without controls in the small window.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the Mixer after an instrument is added, and inspect the effect window.
- [ ] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and the Orchestra and Mixer rows in `openspec/electron-parity.md`.
