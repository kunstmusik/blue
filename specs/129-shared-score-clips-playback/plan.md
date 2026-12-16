# Implementation plan for shared Score and Clips playback

**Spec 129** · **Branch** `codex/clip-launcher` · **Release** Blue 3.0.0 · **Date** 2026-12-07 · [Feature specification](spec.md)

## Summary

Make a quantized launch and Return to Score two source changes inside one running project performance. The first vertical slice is a bass fill at bar 5 and a return at bar 7 while drums, automation and mixer tails continue. Deliver this slice through the actual application in both a fresh **Render on Play** session and an already parked **Always On** session. Audio lifetime is configurable in this feature. Full Blue Live migration, live graph editing and recording a performance into Score remain independent.

## Technical context

| Area | Decision |
| --- | --- |
| Software | Workspace TypeScript, pnpm/Vite+, React/Electron and Blue's native C++17 engine. Use stock double-precision Csound 7 with the existing SDK/ABI checks. Original changes in the existing packages suffice. |
| Target | Blue 3.0.0 on macOS arm64, Windows x64 and Linux x64. Use fixed tempo, the [project playback format](contracts/engine.md) and qualified sound-producing graphs. Retain stereo 44.1 and 48 kHz at 64 samples per block for benchmarks. Advertise profiles only after their actual tests pass. Keep established paths for other projects. |
| Storage | Authored music and render options remain in BlueData and existing XML. Store lifetime preferences in main's machine-local settings. Keep effective sources, generations, evidence and media leases runtime-owned. |
| Capacity and timing | Reuse bounded runtime-score candidate sizes, per-block starts, voice records and retained results. Reserve releases, simultaneous starts and audio entries together. Test actual device callback deadlines at the reference load independently of audio equivalence. |
| Verification | Portable data/codec unit tests, native CTest and stock-Csound audio CI, main-process lifecycle/IPC and browser tests, packaged device trials and exact stock-CSD comparison. Use test-only output taps and deterministic inputs. [Acceptance contract](contracts/parity.md) |
| References | [Design decisions](research.md) · [Model and transitions](data-model.md) · [Validation guide](quickstart.md) |

## Constitution check

| Gate | Pre-research and post-design decision |
| --- | --- |
| I. Portable core | Pass. Put portable event provenance, reader phase and CSD generation in `@blue/data`. Main owns media and external runtimes. Keep imports static and host-neutral. |
| II. Java/project compatibility | Pass. The ordinary Disk generator and Java reference revision anchor ranges, p-fields, tempo, routing and tails. The per-Track selector and optional parked graph are declared TS extensions. Preserve whole-CSD Score, independent resource entry points, and legacy Blue Live Sets. |
| Migration and strict serialization | Pass. No XML fields, migration, new opaque payloads or root UUID. Validate application preferences independently, inherit old missing keys and diagnose malformed values. Compare normalized project saves, Library/BlueShare paths where relevant and standalone exports against existing controls. |
| III. Canonical ownership | Pass. BlueData owns authored content. Main owns settings, orchestration and prepared files, native owns effective audio transitions, renderer projects snapshots. Versioned engine commands, typed IPC, cancellation and safe replacement have named owners and tests. |
| Project history | Pass. No project writer is added for performance. Existing committed edits/undo/redo retain semantic labels and document-bridge paths. Test source masking, normal runtime reconciliation, identities, dirty state and a subsequent Return. |
| IV. Runtime isolation | Pass. Only main starts the bridge, existing legacy engine or offline job. Keep one audible project owner during shared or fallback playback. Renderer and data never access Csound or ZeroMQ directly. |
| Host paths | Pass. Use native paths for file/process APIs, canonical saved-path identity for preference lookup and escaped Csound text or existing safe numeric path transport when embedding media. Test Windows and Unicode paths, failed Save As and clean export. |
| V. Regression evidence | Pass as a design gate. Red regressions first for rejected mixed candidates, stale receipts, terminal Stop, wrong ownership, float32 loss and mid-stem entry. The suite must detect a deliberately wrong reference. No shared playback or hardware qualification is claimed at planning time. |
| Correctness and performance | Pass. Physical output periods, observed xruns, timestamp continuity and p99/max under reference load are measured on controlled machines. All functional cases stay in ordinary CI. Existing profiles and elapsed-time targets retain their own tests. |
| VI. License and provenance | Pass. Use original code, audio fixtures and tests in the existing scopes. App/docs are GPL-3.0-or-later, data, engine client and native engine changes use their existing MIT scopes and notices. Java/Csound and DAW descriptions are behavioral references. No external implementation, audio recording, new dependency or bundled Csound is proposed. Review affected headers and third-party notices before coding. [License map](../../LICENSING.md) |

**Post-design outcome.** Each durable, disposable and external state domain has an owner. A feature-specific capability and an independent replay oracle let the feature fail closed to existing playback without weakening project compatibility or the constitution. Runtime measurements are implementation deliverables.

## Project structure

| Repository location | Existing seam and planned change |
| --- | --- |
| `packages/blue-data/src/score/runtime-score.ts`, `score/runtime-score-provenance.ts`, `clips/clip-playback.ts` | Retain Track and non-Track provenance, eligible authored values and deterministic ordering in a shared candidate. Treat unknown causal dependencies conservatively. |
| `packages/blue-data/src/blue-data/`, `score/track/track-audio-playback.ts`, `score/audio/audio-clip-timing.ts` | Use original orchestra/mixer CSD generation, explicit reader entry and the disk reference adapter. The existing ordinary Disk generator remains the control. |
| `packages/blue-engine-client/src/`, `native/blue-engine/src/protocol/`, `src/ipc/ZmqHandler.cpp` under the native engine | Add one negotiated sidecar with independent publish, control and snapshot semantics. Exercise cross-language byte fixtures and old-client/engine combinations. [Engine contract](contracts/engine.md) |
| `native/blue-engine/src/engine/`, `native/blue-engine/src/csound/RuntimeScoreHost.cpp` | Stage shared sources and native voice ownership, apply them at one block, confirm after perform, retain independent Score/Clip clocks through range/loop/seek and separate transport completion from engine exit. |
| `packages/blue-app/src/main/` | Extract the project-audio coordinator from current mutually exclusive wiring. Preserve EngineBridge as process owner. Reuse clip preparation, runtime Score generation, project identity, settings, existing legacy render and history pathways. |
| `packages/blue-app/src/shared/`, `src/preload/preload.ts`, `src/renderer/` under blue-app | Project both engine and transport state, wire real mode selection and Audio Off, and add accessible per-Track and Return All controls. Keep toolbar, detached panels, meters and external transport clients consistent. [Workbench contract](contracts/workbench.md) |
| `native/blue-engine/tests/`, `packages/blue-app/src/main/`, `packages/blue-app/src/renderer/browser/`, `.github/workflows/audio-clip-correctness.yml` | Check deterministic acoustic, timing, editor and lifecycle behavior in CI with stock Csound. Qualify actual device behavior separately on each release target. |

## Delivery order

1. **Prove the reference.** Record the existing file-score behavior and independent sample comparator, including negative controls. Establish a stock-only per-activation release with two same-target voices, original p3 and release tails. Use independent expected-note derivation and capacity fixtures before replacing the mutual-exclusion checks.
2. **Deliver US1 in both modes.** Implement real device lifetimes and settings, warm/cold startup, common orchestra, original Score timing, per-Track handoff/Return, receipts and accessible feedback. A mode flag in a test harness alone cannot satisfy US1. Compare the synth workflow through its final tail against one stock CSD.
3. **Qualify audio and performance controls.** US2 adds the explicit reader entry and precision-safe preparation. US3 adds Clips-first join, scene/Return All, scoped stops, seek and looping using the same boundary transaction. Their tasks use independent fixtures and converge on shared native files in sequence.
4. **Protect the existing composing workflow and release.** US4 hardens long preparation, cancellation, idle CPU/device ownership, fallback, editing and offline rendering. Run packaged verification in both lifetimes on all supported targets before documenting availability.

Feature artifacts are [specification](spec.md), [quality checklist](checklists/requirements.md), [research](research.md), [data model](data-model.md), [engine](contracts/engine.md), [workbench](contracts/workbench.md), [parity](contracts/parity.md) and [quickstart](quickstart.md).
