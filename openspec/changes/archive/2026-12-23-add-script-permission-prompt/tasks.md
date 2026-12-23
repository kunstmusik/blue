## 1. Permission

- [x] 1.1 Ask before any user action runs a script and continue the action after Allow.
- [x] 1.2 Remember a project with the fingerprint of its scripts and ask again after an outside change.
- [x] 1.3 Find the Blue Java helper without a launch option.

## 2. Settings and messages

- [x] 2.1 Add the Scripts settings page and the project's script status.
- [x] 2.2 Replace messages that name launch options.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in Java and real-engine tests.
- [x] 3.2 Visual — Compare matched GPUI screenshots of the prompt with existing prompts, and the Scripts page with Electron's settings layout.
- [x] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.4 Review — Obtain an independent adversarial security review, resolve findings and rerun affected tests.
- [x] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the script rows in `openspec/electron-parity.md`.
