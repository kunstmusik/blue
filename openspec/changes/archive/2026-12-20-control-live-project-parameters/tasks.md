# Tasks

## 1. Manual bindings and gestures

- [x] 1.1 Refresh Electron Mixer, Score Audio head, instrument and effect control states from the sources in the design before implementation. Record actual edit, automation lock and failure behavior at ordinary and constrained zoom, including a detached Mixer.
- [x] 1.2 In the existing GPUI project change router and Player, match committed numeric controls and gate intents to the immutable run bindings. Test known and missing bindings, same-name effects, edits to graph and Event flags, stale project, no-op, rejected input, undo/redo and independent pending-start invalidation.
- [x] 1.3 Wire existing Mixer, BSB and effect gestures to the off-thread run-scoped request queue. Test coalesced previews, single commit, ordered drain or fence on cancellation, unresolved retirement, blur or dock, newer revisions, close and stop/replay. Reproduce A → queued B → restore A with a matching A read before delayed B drains. Verify the read alone never confirms restoration. Cover enabled automation seeded as fixed with no installed definition.
- [x] 1.4 Confirm in the real engine the independent output effect of a fader, pan, Send and numeric instrument/effect targets. Exercise a same-name negative control and verify continuation without recompile or a restarted note. For BlueX7 or i-rate BSB next-note controls, prove independent held-voice and next-note behavior before admitting them or verify explicit replay instead.

## 2. Linked gates

- [x] 2.1 In the GPUI Player and Mixer/Audio header publication path consume `project/csd/playback/gates.rs` bindings. Test ordered write failure, duplicate or lost reply, applied-token readback, incompatible capability, server retirement and a newer vector from a detached window.
- [x] 2.2 Verify audible Master mute, linked Audio mute, source mute, return solo and excluded dry/send outputs through commit, undo and redo. Verify both views agree and authored Event flags and savepoints survive. In `workbench/mixer/meters.rs`, prove unchanged meter ownership through compatible commit, undo and redo, and clearing on topology or generation change. Verify a repeated pass uses latest confirmed values and gate state without scripts or deferred values.

## Delivery

- [x] 3.1 Checks — Run focused Player, Mixer and Score header cases, `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Run `pnpm rust:verify` for any shared model, output or bindings changes and record actual engine and PCM checks separately.
- [x] 3.2 Licensing — Confirm the existing Phase 71 transport, attributed wire references and bundle notices. Review inventory changes if required.
- [x] 3.3 Review — Independently review callback and gesture ordering, history and draft composition, manual/automated ownership and all gate receipt outcomes. Resolve findings and rerun affected checks.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` with project history, delivery, diagnostics and sound results.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots of manual controls and gate states, including automated and replay-required states, using the same fixture, theme, size, scale and zoom. Verify actual commands from the detached Mixer.
