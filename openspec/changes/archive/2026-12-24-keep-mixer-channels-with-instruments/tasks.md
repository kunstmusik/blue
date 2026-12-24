## 1. Project data

- [x] 1.1 Create and link a channel for each instrument in Orchestra edits.
- [x] 1.2 Move, rename and remove the channel with its instrument, with exact undo.
- [x] 1.3 Remove a linked Track or Track group with its channels.
- [x] 1.4 Keep the pass playing and its Mixer controls working after an instrument or Track edit.
- [x] 1.5 Keep the pass playing after every Mixer edit.
- [x] 1.6 Match Electron's Mixer defaults in new projects.

## 2. Desktop

- [x] 2.1 Show the strip at once and remove the messages that refused these edits.
- [x] 2.2 Open an effect without controls in the small window.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Visual — Compare matched Electron and GPUI captures of the Mixer after an instrument is added, and inspect the effect window.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and the Orchestra and Mixer rows in `openspec/electron-parity.md`.
