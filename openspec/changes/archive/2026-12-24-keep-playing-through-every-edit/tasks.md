## 1. Playback

- [x] 1.1 Keep the pass playing after every edit, undo and redo.
- [x] 1.2 Keep a Play in preparation when the project is edited.
- [x] 1.3 Show the notice only when something waits.
- [x] 1.4 Compile again for a Play, launch or audition from a Project Audio session that is out of date.
- [x] 1.5 Keep the playhead and recorded automation with the compiled transport.
- [x] 1.6 Keep playing through Save and Save As.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 2.2 Visual — Compare matched Electron and GPUI captures of the transport after an edit during playback.
- [x] 2.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 2.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 2.5 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and the playback rows in `openspec/electron-parity.md`.
