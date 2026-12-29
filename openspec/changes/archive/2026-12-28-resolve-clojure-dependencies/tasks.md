## 1. Permission

- [x] 1.1 Ask before downloading and apply the three choices.
- [x] 1.2 Remember a project with its exact list and allow removal in the settings.

## 2. Loading

- [x] 2.1 Load allowed libraries once in each Clojure session.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in Java tests.
- [x] 3.2 Visual — Compare matched GPUI screenshots of the prompt and the settings list with existing GPUI prompts and settings. See Phase 335 Permission surfaces in desktop-workbench evidence.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial security review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the Clojure rows in `openspec/electron-parity.md`.
