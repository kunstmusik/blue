## 1. Playback

- [ ] 1.1 Keep the pass playing after every edit, undo and redo.
- [ ] 1.2 Keep a Play in preparation when the project is edited.
- [ ] 1.3 Show the notice only when something waits.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [ ] 2.2 Visual — Compare matched Electron and GPUI captures of the transport after an edit during playback.
- [ ] 2.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 2.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 2.5 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and the playback rows in `openspec/electron-parity.md`.
