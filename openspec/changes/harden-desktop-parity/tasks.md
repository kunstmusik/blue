## Corrections

- [x] 1.1 Separate settings and examples, guard updates and correct library migration and exchange.
- [x] 1.2 Protect mixer ownership and UDO dependencies on removal and renumber.
- [x] 1.3 Reconcile playback, immediate launches, pause and held MIDI.
- [x] 1.4 Supervise child processes and validate staged render and media ownership.
- [x] 1.5 Exercise independent clients on a shared disposable library.
- [ ] 1.6 Fix Score, window and transport interactions.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm rust:libraries:test`, `pnpm spec:check` and `git diff --check`.
- [ ] 2.2 Licensing — Review dependencies, platform services and notices.
- [ ] 2.3 Review — Independently review each batch and verify corrections.
- [ ] 2.4 Evidence — Record results in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots for visible changes.
