# Phase 74 — One scheduled Score revision

## Context

At `ac848de00`, `rust/crates/blue-data/src/project/csd/playback/runtime.rs` returns startup, event strings, enabled targets and a signature. The differential in `rust/parity/playback4.mjs` covers that builder. It leaves eligibility, event provenance, engine publication and audible adoption untested. It rejects enabled mixers and builder controls. The ordinary server from Phases 66.5 and 71–73 owns complete scores. Reuse its lifecycle and transport.

## Goals / Non-Goals

Change one future note in a directly placed PianoRoll during a supported run, then undo and redo without duplicate attacks. Start with one numeric GenericInstrument, independent finite notes and no Tracks, media, scripts, extra global events, processors, Mixer or parameter bindings. Require a stable startup signature and unambiguous occurrence mapping. Full Clips, shared stock Score, hot changes, arbitrary p-fields, Blue Live and new device preferences remain separate changes.

## Electron UI reference

At `ac848de00` inspect `packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx`, `ToolbarDisplays.tsx` and `packages/blue-app/src/main/shared-project-playback.ts`. The running macOS capture of `mixer-insert-study.blue` shows the normal dark transport at 2×, 1200×768 and 100% zoom. Blue transport buttons lead into a bright Pause and square Stop, follow, loop and power. The dark Playhead and Selection readouts stay centered. At 900×650 and 120% zoom the readouts move above the controls. The captured Mixer case is the unaffected playback baseline. It does not demonstrate a revision indicator.

Before UI work, capture a qualifying Score, including pending, applied and rejected outcomes where reachable. The Electron status view is conditional on the runtime path. Check how the shared path reports failures. Retain the existing controls, theme and layout. Use existing status and Output surfaces for the applied and requested revisions and recovery reason when Electron hides the runtime badge for a shared session. Record any difference with matched captures. Avoid a second play control.

## Decisions

1. **Use the current shared host for Score only.** Follow `packages/blue-app/src/main/main.ts`, `shared-project-playback.ts`, and `specs/129-shared-score-clips-playback/contracts/engine.md`. The older standalone v6 profile has constrained null-device readiness. Negotiate protocol v2, `runtime-score-shared-v1`, required embedded features and the actual compiled instance's readiness for its Csound ABI, layout and device. Exercise an unscoped Score and no Clip launches. Treat shared stock as a distinct mode. It embeds the original score and cannot prove replacement of scheduled events.
2. **Prepare from committed state.** Above the existing low-level builder, use a detached, revision-bound projection and stable placement, note and expansion identity. Compare with `packages/blue-data/src/score/runtime-score.ts` and `packages/blue-app/src/main/runtime-score-candidate.ts`. Validate numeric fields, ordered simultaneous attacks, enabled targets, tempo, render window, release tail, startup signature and announced limits. Match the candidate preflight for autonomous scheduling, warm clocks, includes and random seeds. Reject unsafe mappings or missing support before dispatch. Shared scheduled automation consumes project beats at adoption. Ordinary server curves use elapsed seconds. Keep the two owners exclusive and route all automated projects to the verified ordinary path until separately qualified.
3. **Send one immutable revision.** The native worker prepares and publishes against the last applied revision. Use shared publish, control and read (`0x36`, `0x37`, `0x38`). Publish identifies a session and generation, revision and expected applied revision. Inspect the owner's applied snapshot and ordered application records. Command IDs, transport run tokens and retained command results belong to control requests. They cannot prove publication. Local cancellation cannot retract an admitted update. On a lost reply, reconcile the correct kind of identity. If unavailable or overflowed, report uncertainty and retire the run before any restart. Do not transfer legacy query or abandon semantics to a different opcode.
4. **Keep history and playback distinct.** Admit only a verified future note move with unchanged dependencies, including the corresponding undo and redo, through the Phase 72 classifier. Check both the old and proposed onset before sending. Shared publish has no latest-application-frame guard. Guarantee attack continuity only for confirmed application before both onsets in the same pass. For a late or indeterminate adoption, show uncertainty and retire the run before replay. Do not claim the attempted move was inaudible. Advance the committed project independently. Leave the last applied revision audible on a definite rejected candidate and mark the current edit pending or failed with a reason. Stop on incompatible changes. Use ordinary fallback only on initial ineligibility, after full retirement and only for the still-current Play request. Ignore stale UI callbacks after stop, close or replacement and continue necessary host cleanup.

## Risks / Trade-offs

A local success may precede or outlive actual adoption. Compare applied records with onset samples and a continuous held voice under a controlled clock. The null capture can run faster than the editor. Use a deterministic engine test barrier or parked transport to place edits, plus a separately paced rolling case. Keep tests for simultaneous notes, pause, loop boundaries, late changes, cancellation, seek behavior where supported and teardown. Do not infer full historical spec 124 or 129 parity from this fixture.

## Migration Plan

Start opt-in and qualify against ordinary playback and a performed disk reference. Expand only the tested allowlist. Disable shared selection on failure and keep saved projects, ordinary playback and controls intact. No project migration is needed.

## Constitution and license review

Use original Rust and GPUI code under GPL-3.0-or-later. Read existing Blue application, MIT data, client and native engine contracts in place. Preserve fixture attribution, engine SDK and notices. Revalidate any transport dependency or native fixture change under `LICENSING.md`. No Csound redistribution, new device grant or new public ABI is proposed.
