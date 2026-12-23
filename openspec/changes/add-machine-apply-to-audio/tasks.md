## 1. Playback

- [ ] 1.1 Prove instrument replacement on a sounding pass and record the result.
- [ ] 1.2 Compile a replacement for one Machine and refuse changes that need a new Play.
- [ ] 1.3 Send the replacement, reject stale results and keep it for loops and restarts.

## 2. Machine editor

- [ ] 2.1 Add Apply to Audio with its states and messages.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [ ] 3.2 Visual — Compare matched Electron and GPUI captures of the Machine editor header.
- [ ] 3.3 Licensing — Confirm that no dependency, asset or C++ source changed.
- [ ] 3.4 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [ ] 3.5 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and the Machine rows in `openspec/electron-parity.md`.
