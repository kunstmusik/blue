# Tasks

## 1. Prepare a limited Score safely

- [ ] 1.1 Capture the Electron Score and transport before changing GPUI. Record the revision, project, zoom, layout, execution path and visibility of pending or failed status. Keep the unaffected Mixer baseline for comparison.
- [ ] 1.2 In `rust/crates/blue-data/src/project/csd/playback/runtime.rs` and the Score projection build a detached candidate for one numeric instrument and placed PianoRoll. Test a held tone, distinguishable future and simultaneous attacks, stable occurrence keys, simultaneous order and the selected range through a move, undo and redo.
- [ ] 1.3 Extend `rust/parity/playback4.mjs` and the relevant native and WASM adapters. Compare high-level preparation and events with live TypeScript. Reject unsupported startup code, autonomous scheduling, unstable seeds, includes, global events, ambiguous note mappings and payload limits. Confirm mixer and automation fixtures retain ordinary playback eligibility.

## 2. Adopt a shared revision

- [ ] 2.1 In the `blue-host` worker compare framing with `native/blue-engine/tests/fixtures/shared-playback-wire.tsv` and the live client. Exercise malformed lengths, readiness, incompatible layouts, optional fields, stale owners and qualified control, publish and read requests.
- [ ] 2.2 In `apps/blue-gpui/src/engine.rs` and the project playback coordinator bind qualified launches to one run and one shared transport. Verify initial fallback only after retirement. Test loss of readiness, stop, replay, device failure, pause or seek where supported, loop boundaries and project close.
- [ ] 2.3 Extend `project/session.rs` and the history classifier for a qualified future note move. Verify commit, undo, redo, saved state, stale startup and incompatible edit invalidation. Confirm cancellation of a draft never sends events.
- [ ] 2.4 Check applied snapshots and records separately from transport command results. Simulate rejection, overflow, lost acknowledgments and delayed application past either old or new onset. Confirm requested versus applied status, retention on known rejection and retirement on uncertainty. Ensure delayed results from another frame or owner cannot republish.

## 3. Prove adoption in sound

- [ ] 3.1 Run a real qualified shared null-backend case using the existing engine capture and independently performed disk reference. Assert exactly one timely attack at the revised onset, continuous held voice, matching release and stable simultaneous order. Reject a deliberately doubled attack.
- [ ] 3.2 Exercise a paced rolling move with undo and redo, plus a missed window, complete Stop and a second run. Compare engine-frame records to captured samples. Separate qualified hardware checks from deterministic test profiles. Show that ordinary automated playback still uses elapsed seconds.

## Delivery

- [ ] 4.1 Checks — Run focused engine, wire, model and Player cases, `pnpm rust:verify`, `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Run shared tests and lint for cross-package changes.
- [ ] 4.2 Licensing — Confirm in-tree wire fixture provenance, application and client terms and applicable engine and Cargo inventories. Verify notices for changed packaging.
- [ ] 4.3 Review — Independently challenge timing and dependency qualification, lost replies, double attacks, ownership and history. Resolve findings and rerun affected checks.
- [ ] 4.4 Evidence — Record fixture, engine profile, traces, checks, limits and recovery behavior in `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 4.5 Visual — Compare matched Electron and GPUI screenshots of playback and status at the same state, size, theme, display scale and zoom. Document unreachable states, any deliberate differences and detached frame behavior.
