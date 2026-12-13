# Implementation plan for standalone launcher controls and playback feedback

**Feature 127** · **Branch** `codex/clip-launcher` · **Date** 2026-12-05 · [Feature specification](spec.md)

## Summary

Give a performer a keyboard-accessible Track Stop, Stop All Clips and cancellation of a pending Track stop. Keep their standalone clock running through silence. Report each confirmed instance's phase and audible revision, identify the contributing scenes and draw a separate source playhead in the bin AudioClip editor. Give a composer a targeted, non-executing eligibility assessment before launch.

Reuse the Clips v5 desired-set publication. An additive status query supplies the phase and revision that only the native cursor knows. Main owns preparation, ordering, media observations and the shared status read. Each renderer draws from one ordered projection. Implement the three user stories in independently verifiable increments. [Research decisions](research.md) · [Data model](data-model.md)

## Technical context

| Area | Choice |
| --- | --- |
| Platform and dependencies | Existing TypeScript workspace, Electron 44.9, React 19, Vite+/Vitest/Playwright, C++17 native Blue Engine, ZeroMQ and stock Csound 7. Support macOS, Windows and Linux. |
| Storage and scope | All new state is session or view state. Existing BlueData, XML, project history and original recording ownership continue to govern authored content. The editing surface is the standalone Clips grid and its bin editor. |
| Scale and precision | Bound snapshots to the current 128-instance limit. Use the [project playback format](../129-shared-score-clips-playback/contracts/engine.md) and constant effective tempo. At a common observation frame, projected progress must agree with the engine reference within one control block. |
| Work and lifetime | Extend native fixed-capacity capture. Encode on the control side. Keep one regular main poll for all windows and stop view animation at idle/hide. Perform bounded async eligibility work for the selected target only. |
| Tests | Cross-language golden payloads, owner/controller and source tests, native block reconciliation, actual Csound rendered signals and Chromium keyboard/secondary-window tests. Timed performance acceptance is a separate opt-in run. |

## Constitution check

| Gate | Before research | After design |
| --- | --- | --- |
| Portable data core | PASS. Reuse source and timing rules. | PASS. Only pure validation/projection math may enter the MIT data package. Keep filesystem, IPC, DOM and host imports outside it. |
| Java compatibility and migration | PASS. This is a standalone Blue 3 performance feature. | PASS. Java Blue baseline `3ca3f40579c4` and the existing 125/126 contracts still apply. No new XML field, project migration, standalone resource reader/writer or exported CSD change. Verify saved Score/Clips/Blue Live and reopened legacy content. [Compatibility evidence](../125-clips-scene-authoring/research.md) |
| Canonical state and history | PASS. BlueData owns authored work. | PASS. Native owns phase, main owns the performance and views own cursor/zoom. Controls/inspection leave history, dirty state and serialized content untouched. Existing authored edits and undo/redo reconcile at a wrap through the established document bridge. |
| Runtime isolation and host paths | PASS. Preserve typed host boundaries. | PASS. Preload exposes serializable commands, results and view status. Main owns file/header checks and original recording identity. Native owns the real-time clock. Preserve bin-relative lookup and native path comparison. Exercise synthetic Windows paths plus native OS CI. |
| Lifecycle and gestures | PASS. Review competing actions and cleanup. | PASS. Track receipt, preparation, publication, confirmed state and teardown by performance/instance identity. Release aborted leases and prevent stale callbacks or a detached view from acting on a new performance. [Lifecycle guidance](../../docs/modularization.md#lifecycle-and-gesture-review) |
| Verification | PASS. Stock audio and focused contract tests are available. | PASS. Exercise the compatibility pairs, sample/frame agreement, scene atomicity, keyboard and two windows using the [validation guide](quickstart.md). Run workspace tests, lint and main/preload/renderer builds. |
| Correctness and speed | PASS. Deterministic functional workloads in ordinary CI. | PASS. Assert poll/render counts and stale behavior using fake clocks. Keep 128-instance, both sample rates and real audio behavior in correctness. Any wall-time comparison follows the [reference-machine procedure](../../docs/performance-testing.md). |
| Licensing and provenance | PASS. Original changes within existing component scopes. | PASS. Original MIT data, client and native code, existing GPL-3.0-or-later app and GFDL manual. Existing shipped third-party notices continue to apply. No copied Java/vendor source, new dependency, recording, or bundled asset is planned. [Repository licensing](../../LICENSING.md) · [Manual license](../../docs/manual/COPYING.GFDL) |

## Project structure and implementation order

| Increment | Existing implementation seams and deliverable |
| --- | --- |
| Shared identity and ordering | Extend `packages/blue-app/src/shared/clip-playback.ts`, `src/main/clip-playback.ts`, `src/main/main.ts`, `src/preload/preload.ts` and `src/renderer/types/global.d.ts` in the app. Bind requests and snapshots to the document session and current performance. Track first-launch preparation before engine admission. |
| 1. Scoped stops | Extend main's command queue and target-aware cleanup, reusing `native/blue-engine/src/engine/RuntimeScoreClips.cpp` full-set semantics. Wire keyboard controls through `ClipsPanel.tsx` and `clips/use-clip-playback.ts`. Validate v5 stops independently of enhanced timing. |
| 2. Confirmed feedback | Extend native `RuntimeScoreClips.cpp`, `RuntimeScoreSession.{h,cpp}`, `CsoundEngine`, protocol/capabilities and `ZmqHandler`. Update `packages/blue-engine-client/src/runtime-score-protocol.ts`, capability and client negotiation. The app's `engine-bridge.ts` reads the negotiated snapshot and `clip-playback.ts` joins origin/media. Render grid and editor updates from that stream. |
| 3. Eligibility | Share preflight-safe checks in `packages/blue-data/src/clips/clip-playback.ts`. Add a targeted read alongside playback in main/preload. Reuse main's canonical file resolution and bounded header checks. Expose the check from bin and scene menus in `ClipsPanel.tsx` and report to Project Messages and keep final launch validation atomic. |
| Release validation | Add C++/TypeScript golden vectors, focused controller and browser regressions, stock Csound capture, legacy reopen/round-trip and actual docked/detached checks. Update the Clips manual and record evidence against a commit. |

Phase 0 decisions are in [research](research.md). Phase 1 defines the [state lifecycle](data-model.md), [native and control contract](contracts/playback.md), [workbench and eligibility contract](contracts/workbench.md), and [acceptance procedure](quickstart.md). The first independently shippable increment is the scoped controls. Shared Score/Clips ownership, Return to Score, capture, new source families and controller mapping belong to later work.
