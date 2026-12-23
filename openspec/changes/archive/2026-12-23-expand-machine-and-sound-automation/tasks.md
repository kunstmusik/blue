## 1. Playback

- [x] 1.1 Record owner, placement, parameter and envelope for private Machine channels without changing generated text.
- [x] 1.2 Deliver Machine values, previews, presets, undo and redo to every channel of the edited Machine.
- [x] 1.3 Create, update and delete Machine automation on the running pass for each placement envelope.
- [x] 1.4 Compile Machines with Both output and controls. Repeated placements and pattern rows are still refused; see the design.

## 2. Sound Automation editor

- [x] 2.1 Draw the other enabled lines behind the selected line.
- [x] 2.2 Draw the moving playback cursor.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Visual — Compare matched Electron and GPUI captures of the Sound Automation editor.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/csd-generation/evidence.md` and the Machine rows in `openspec/electron-parity.md`.
