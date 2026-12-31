## 1. Live controls

- [x] 1.1 Deliver BSB, BlueX7 and mixer control edits to a running Clips session.
- [x] 1.2 Keep controls live after launch, scene change, return to Score and loop repeats.

## 2. Graph and contents

- [x] 2.1 Accept several instruments, BlueX7, UDOs, function tables and tempo.
- [x] 2.2 Accept mixers with effects, Sends and buses.
- [x] 2.3 Generate clips from all script-free sound objects with note processors.
- [x] 2.4 Generate script clips under existing permission.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.3 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/csd-generation/evidence.md` and the Clips rows in `openspec/electron-parity.md`.
