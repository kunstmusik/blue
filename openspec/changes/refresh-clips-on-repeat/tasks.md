## 1. Clip updates

- [ ] 1.1 Prepare single clips for a compiled graph.
- [ ] 1.2 Send later revisions to the engine and handle rejected and uncertain replies.
- [ ] 1.3 Update loops at their repeat and use the latest version for launches.
- [ ] 1.4 Show the notice only for clips that wait.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [ ] 2.2 Visual — Compare matched Electron and GPUI captures of the Clips panel after an edit of a playing loop.
- [ ] 2.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 2.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 2.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/csd-generation/evidence.md` and the Clips rows in `openspec/electron-parity.md`.
