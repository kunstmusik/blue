## 1. Settings & model

- [x] 1.1 Add typed `ProjectDocument::apply_new_project_defaults` in `blue-data` with atomic validation and mixer cleanup.
- [x] 1.2 Add `ProjectDefaults` persistence, validation, `Defaults::project_xml` integration, and `Default UDO Style` wiring.
- [x] 1.3 Add all remaining Project Defaults controls to Settings → Project Defaults with disabled states, Cancel, and Reset.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify` and `pnpm test:governance`.
- [x] 3.2 Visual — Compare matched Electron and GPUI captures of Settings → Project Defaults in the dark theme at 100% zoom. See Phase 335 Project Defaults in desktop-workbench evidence.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the Settings row in `openspec/electron-parity.md`.
