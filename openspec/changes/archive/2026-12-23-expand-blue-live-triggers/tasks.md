## 1. Preparation

- [x] 1.1 Prepare non-script cells and processors through the Score generator, matched with Electron.
- [x] 1.2 Prepare script cells under existing grants and refuse the others without a host call.
- [x] 1.3 Accept the targets and note values that the powered session supports.

## 2. Desktop

- [x] 2.1 Prepare on a bounded background worker with cancellation and stale-result checks.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Licensing — Confirm that no dependency, asset or C++ source changed.
- [x] 3.3 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and the Blue Live rows in `openspec/electron-parity.md`.
