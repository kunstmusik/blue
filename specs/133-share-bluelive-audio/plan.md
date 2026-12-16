# Implementation Plan: Shared Project Audio for Blue Live and Piano Roll audition

**Branch** `codex/clip-launcher` · **Date** 2026-12-14 · **Input** [Spec 133](spec.md)

## Summary

Use a single Project Audio lifetime for transport, Live and preview. Keep Blue Live authoring for projects with or without Tracks. Route explicit evaluation directly to the running Csound.

## Technical Context

| Area | Decision |
| --- | --- |
| Stack | Strict TypeScript 5, React 19, Electron 44, C++17, stock double Csound 7 and existing ZeroMQ client. No new dependency. |
| Platform and scope | Desktop macOS arm64, Windows x64 and Linux x64. One active project and realtime device owner across main and detached editors. |
| Storage | Existing BlueData and XML, existing local mode and MIDI preferences. No new persistence. |
| Timing | Schedule Live against the continuous audio clock. Keep the existing shared playback budgets, per-activation cancellation and scoped tails. No new wall-clock thresholds. |
| Tests | Workspace Vite+, Chromium, CTest, real-engine integration, independent disk CSD comparisons and packaged desktop checks. |

## Constitution Check

Initial review against constitution 4.1.0 passes before research.

- **I · Portable core** PASS. Only pure musical preparation in data, with top-level static imports. No host APIs.
- **II · Java and migration** PASS. Preserve LiveData, LiveObject sets and PianoRoll fields and historical reading and writing under existing XML contracts. Compare Java generation before implementation. No changes to project, standalone, disk, library or BlueShare schemas or migration ordering. Shared power, audition and ignoring old launch flags are deliberate workflow differences.
- **III · Ownership and history** PASS. Main owns BlueData and the audio session. Transient inputs never write the project. Existing edited notes, sets and text retain typed commits, semantic labels, cancellation and undo/redo checks.
- **IV · Isolation and paths** PASS. Typed, validated preload and versioned engine-client boundaries. Main retains processes, devices, Java, native paths and ZeroMQ. No new path forms or persistence.
- **V · Evidence** PASS. Include contracts, fixture round trips, input races, real Csound comparisons, desktop checks, type checks, lint and builds. Keep correctness in ordinary CI. No new elapsed-time budget. Controlled device work remains separate.
- **VI · Licensing** PASS. Under [LICENSING.md](../../LICENSING.md) the app uses GPL-3.0-or-later and data, client and native engine use MIT. Original work only within each scope. Use Java as behavioral evidence only. No translated source, new dependencies, assets or notice changes. Check local notices and headers before implementation.

## Project Structure

### Documentation (this feature)

- [Requirements](spec.md) and [review checklist](checklists/requirements.md)
- [Research decisions and Java reference](research.md)
- [State ownership](data-model.md) and [desktop](contracts/desktop.md), [engine](contracts/engine.md) and [verification](contracts/verification.md) contracts
- [Quickstart](quickstart.md) and [implementation sequence](tasks.md)

### Source Code (repository root)

| Responsibility | Existing integration points |
| --- | --- |
| Project and preparation | `packages/blue-data/src/live/`, `src/score/runtime-score.ts`, `src/blue-data/csd-policy.ts`, `src/sound-objects/piano-roll.ts` under the data package |
| Audio owner | `packages/blue-app/src/main/project-audio-coordinator.ts`, `shared-project-playback.ts`, `engine-bridge.ts`, `blue-live-trigger-controller.ts` and the composition root `main.ts` |
| Desktop | `packages/blue-app/src/shared/`, `src/preload/`, `src/renderer/` under the app package |
| Engine boundary | `packages/blue-engine-client/src/`, `native/blue-engine/src/protocol/`, `src/ipc/`, `src/engine/` and `src/csound/` under the engine |
| Evidence | Package tests, `native/blue-engine/tests/cpp/`, `.github/workflows/audio-clip-correctness.yml`, `docs/manual/` and this spec |

Use dedicated performance modules for input ownership, event preparation and IPC validation. Keep lifecycle policy in the coordinator. Follow the [lifecycle review](../../docs/modularization.md#lifecycle-and-gesture-review) for timers, native queues, gesture cancellation and stale completion. Existing large composition roots only connect these boundaries.

## Delivery design

1. **Prove the native boundaries first.** Test the current stock wait, managed activation limits and raw compile or event-string behavior with stock Csound 7.0 and 7.1. Cover channel pointer lifetime, diagnostic attribution, release before acknowledgement, text p-fields, named targets, audible duration and a faulting child. Preserve startup code paths. A missing capability must be visible and ordinary playback must survive.
2. **Build shared foundations.** Negotiate independent input and evaluation features. Add fenced, one-owner admission and release with deterministic receipts. Implement explicit Power, automatic use accounting and cleanup before switching the UI. Keep stable IDs and original bindings through Apply. Reuse the installed mix and one publication stream. Keep native callback work bounded.
3. **Deliver the first musical slice.** Port selected and enabled cell preparation to structured events. Power a zero-Track project and then overlay a set on shared Score and Clips. Where Score needs whole-project interpretation, preserve ordinary Play and offer stopped live-only preparation within the same owner. A failed join preserves the running session. Do not claim a silent parked stock host as ready.
4. **Move remaining clients.** Move MIDI and Repeat to exact ownership and session arming. Route Evaluate directly without source inspection or playback policy. Preserve extraction, Output and errors. Remove retired command, process and store paths once their consumers have moved. Keep a usable application at each checkpoint by switching dependent handlers together.
5. **Add preview.** Resolve editor identity in main, prepare the grabbed note and its directly overlapping selected companions as one atomic batch, and bind a private input owner to each sounding batch. Exercise selection, pitch changes, cancellation, authoring and independent MIDI release. Do not invoke whole-object audition.
6. **Verify and document.** Keep opt-in speed collection separate. Compare real performances to independent renders, test prior capabilities, update manuals and report remaining physical evidence before stable release.

### Post-design Constitution Check

All six principles pass at design review. The state and desktop contracts assign each transition, cancellation and history writer. The engine contract retains generation checks, serialization, scoped failures and old peer behavior. Direct evaluation deliberately allows arbitrary Csound effects. The verification contract covers deterministic parity, isolated faults, path portability through existing native helpers and physical evidence. Legacy flags are retained without changing XML. No code or material crosses a license boundary. No constitutional exceptions requested. Implementation evidence remains to be collected.

## Pre-generated SoundObjects (FR-014, FR-015)

Use the existing full-range Score traversal on a detached copy, including the same placement transforms as ordinary rendering. The data package owns an isolated QuickJS session per scripted preparation and disposes it on success and failure. On-load code populates that session, including definitions in solo-excluded layers. This deliberately isolates speculative playback from the project console. Attach placement and source ordinal before repetition, retain native Piano Roll note keys and use the existing event, field and repetition limits. Reuse raw notes from the same detached placement if optional orchestra preparation retries. Associate the lists with the installed startup through a weak reference. Main supplies that startup only for reader window extensions at the same Score revision. Seeks and Clips-first joins can then update readers without running the generators again. Check event and p-field budgets as JavaScript, JMask, Pattern and Tracker produce notes. Keep JMask's existing seed and field-copy semantics. A new revision may yield new output for unseeded sources.

| Owner | Event | Result |
| --- | --- | --- |
| Main | Power, automatic startup or Score revision | Prepare a detached candidate for the current project generation. Check cancellation and revision before publication. |
| Data | Successful generation | Return validated events separately from startup Csound text. Release temporary script state. |
| Main | Rejected or stale preparation | Discard candidate. Keep the installed revision on edit. At startup preserve the existing compatibility decision. |
| Engine | Play, seek, loop or Stop while powered | Consume the installed events without calling the generators. Power off retires the generation. |

The existing six constitution checks apply. Original MIT data and GPL application changes use existing QuickJS, IPC and native scheduling. No new dependencies, copied Java source, project fields, device owners or history entries. Java Blue's JavaScriptObject.generateNotes establishes script, parse, processor, timing and offset order. Compare deterministic full timelines because ordinary subrange generation can skip earlier stateful scripts.
