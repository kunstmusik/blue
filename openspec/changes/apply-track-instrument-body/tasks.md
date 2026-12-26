## Implementation

Portable admission belongs in scheduled.rs and live_orchestra.rs. Player owns managed publication and workbench/track_instrument.rs owns the editor command.

- [ ] 1.1 Record the running Electron baseline in design.md before changing GPUI. Include the source, actual capture conditions, interaction order and intentional differences.
- [ ] 1.2 Prove the startup refusal, then add stable Track admission and negative tests for renumber, duplicate name, remove/reinsert, changed dependencies and stale run. Compare ordinary native and WASM CSD with TypeScript.
- [ ] 1.3 Wire the managed worker and editor. Test click, focused shortcut, IME, conflict, delayed reply after close, save/undo/redo, removal, unsupported pass, stop and replay.
- [ ] 1.4 Use paced silent PCM to compare successive notes before and after Apply, rejection and corrected retry. Check continuity of an overlapping held note and isolation of another managed project independently.

- [ ] 1.5 Give Apply its own request and cancellation identity in engine/server/scheduled.rs. The scheduled worker observes consecutive project revisions, but an explicit request may target the already committed revision. Test Apply after Save or blur, same-revision retry after rejection, post-adoption initialization rollback, and pause then close before resume. Require no duplicate history entry or stale queued submission.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [ ] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/host-execution/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready apply-track-instrument-body` before sync and archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots in both sizes and states from design.md. Record differences and repeat after fixes.
