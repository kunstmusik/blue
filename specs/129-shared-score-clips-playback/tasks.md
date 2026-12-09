# Tasks for shared Score and Clips playback

**Spec 129** · **Blue 3.0.0** · **Branch** `codex/clip-launcher` · [Plan](plan.md) · [Specification](spec.md) · [Quickstart](quickstart.md)

Paths are relative to the repository root. Files for shared playback that do not yet exist are created by their named tasks. A `[P]` task can proceed alongside other indicated tasks when its phase prerequisites are satisfied. Story tests establish a failure before the corresponding change and run again after integration.

## Phase 1 · Setup

Create portable musical fixtures and an independent comparator before changing scheduling behavior.

- [X] T001 [P] Create the original eight-bar fixture generator in `packages/blue-data/src/test-support/shared-playback-project.ts` with two same-target Tracks, independent unscoped Score material, off-grid and simultaneous notes, an automated reverb, and a recognizable stereo stem. Keep fixture assets synthetic and reproducible.
- [X] T002 [P] Record ordinary Score, selected-range, release-tail and project XML controls in `packages/blue-data/src/blue-data-csd-disk.test.ts` against the Java evidence in `specs/124-runtime-score-scheduling/research.md`. Verify that the existing ordinary Disk generator remains an independent baseline.
- [X] T003 [P] Add a native-precision PCM comparison test in `packages/blue-data/src/test-support/csd-render-fixtures.test.ts` and extend `packages/blue-data/src/test-support/csd-render-fixtures.ts` to decode stock float64 WAV. Reject channel/length differences, non-finite values and a one-sample error at the start or tail.

## Phase 2 · Foundational shared contracts

Resolve the wire contract, source ownership, independent render oracle, master observation and device qualification boundary. Begin story implementation after T004–T010. The correct baseline includes the original ordinary Disk CSD.

- [X] T004 Freeze valid and malformed shared request/snapshot bytes for 0x36–0x38 in `native/blue-engine/tests/fixtures/shared-playback-wire.tsv`. Cover “Wire command IDs start at one. Frame zero is valid. Preserve 64-bit identities and frames across each boundary.” and “A group contains at most one change per Track. Only Playing Clip has an active Clip instance ID.” Include old v2 byte fixtures, duplicate IDs, captured run tokens, reservation/ready/missed outcomes, truncated payloads and overflow.
- [X] T005 [P] Add TypeScript golden and negotiation cases in `packages/blue-engine-client/tests/protocol.test.ts` and `packages/blue-engine-client/tests/capabilities.test.ts`, then implement the additive shared capability, codecs and client methods in `packages/blue-engine-client/src/runtime-score-protocol.ts`, `packages/blue-engine-client/src/protocol.ts`, `packages/blue-engine-client/src/capabilities.ts` and `packages/blue-engine-client/src/engine-client.ts`.
- [X] T006 [P] Exercise the same bytes in `native/blue-engine/tests/cpp/test_runtime_score_protocol.cpp`. Implement bounded decoding, dispatch, old-client behavior and compiled-feature advertisement in `native/blue-engine/src/protocol/RuntimeScoreProtocol.cpp`, `native/blue-engine/src/protocol/Protocol.h`, `native/blue-engine/src/protocol/Capabilities.h` and `native/blue-engine/src/ipc/ZmqHandler.cpp`. Cover “Only the current owner and expected revision can change playback. Each musical command carries the observed transport-run token. Exceeding any advertised bound rejects the complete request before publication.”
- [X] T007 [P] Carry durable Track, unscoped Score, event and instrument provenance from `packages/blue-data/src/score/runtime-score-provenance.ts` through `packages/blue-data/src/score/runtime-score.ts` and the full-orchestra generator in `packages/blue-data/src/blue-data/csd-policy.ts`. Verify “A Track key is positive and maps to one Track per session. Eligible Score material outside Tracks retains a distinct unscoped Score owner.” and “Beats are finite. Each scheduled interval ends strictly after it starts.” Preserve grouping, source order, authored fields, range and automation.
- [X] T008 Create the portable performed-score reference adapter and negative tests in `packages/blue-data/src/blue-data/shared-playback-reference.ts` and `packages/blue-data/src/blue-data/shared-playback-reference.test.ts`. Use the initial authored project and ordered applied actions, with original media/revisions, prior state, inputs and tails, to emit a single stock Disk CSD. An empty action record must reproduce the ordinary control. Independently derive expected dispatch from the high-level changes. Prove stock-only targeted release for two same-p1 voices using original p3 and release time. Drop a native release while keeping the high-level transition to prove the reference catches it before implementing the host.
- [X] T009 Provide a bounded native test observation of the shipping pre-device master and a post-perform receipt drain in `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/tests/cpp/test_shared_playback_capture.cpp`. Register it in `native/blue-engine/tests/cpp/CMakeLists.txt`. Verify equal-frame ordering, detectable overflow, clean shutdown and a deliberately corrupted capture. Avoid allocation, log/file I/O and test tone injection on the audio callback.
- [X] T010 Implement shared preflight and explicit fallback selection in `packages/blue-app/src/main/runtime-score-publication.ts` and `packages/blue-app/src/main/runtime-score-candidate.ts`, with preflight rejection tests in `packages/blue-app/src/main/engine-bridge.test.ts`. Define the native readiness inputs now and return unavailable until T017 verifies the compiled host. Distinguish handshake support, backend/readiness and verified settings. Check combined resources, clock-sensitive or ambiguous global code, finite mixer lifetimes and identity reservations. Return specific reasons and offer a matching profile without changing the saved project.

## Phase 3 · US1 — launch and Return on one Track in both modes

**Priority P1 · MVP.** A musician can launch Bass on bar 5 and return on bar 7 through the real controls in each engine mode. **Independent test.** Run from cold Render on Play and a previously enabled Always On graph. Verify exactly-once bass onsets, preserved drums/automation/reverb, one graph, accurate feedback and an exact stock Disk CSD match.

### Verification

- [X] T011 [P] [US1] Add native red cases in `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp` for the bar-5/bar-7 switch, same-number polyphony across Tracks, a held independent voice, release tails, suppressed/exactly-once boundary notes including adjacent off-grid onsets and the 44.1 kHz/64 early-rounded downbeat in both directions, preflight failure and a post-init terminal fault.
- [X] T012 [P] [US1] Add lifecycle and ownership tests in `packages/blue-app/src/main/project-audio-coordinator.test.ts`. Observe one real host-start request through cold Play and a ready Always On graph, one shared performance across handoff/Return, rejection of delayed Launch/Return/cancel from the run before Stop→Play with the document revision unchanged, a parked graph after warm Stop, cold last-use release, stale async outcomes and explicit Audio Off.
- [X] T013 [P] [US1] Add keyboard and docked/detached projection tests in `packages/blue-app/src/renderer/browser/shared-playback.browser.test.tsx` for pending/applied/cancelled/immediate Return, accessible state, invalidation and identical feedback in the two windows.
- [X] T014 [P] [US1] Create the initial stock-synth comparison in `packages/blue-app/src/main/shared-playback-parity.integration.test.ts`. Capture both lifetimes using a nonzero warm prefix, sparse/dense instrument numbers, same-time ties, observable p1/p2/p3, original mixer/automation, reverb and final tails. Verify the test catches a double onset and a lost release.

### Implementation and acceptance

- [X] T015 [US1] Extend `native/blue-engine/src/csound/RuntimeScoreHost.cpp` and `native/blue-engine/src/engine/RuntimeScoreReconciliation.cpp` to dispatch original qualifying orchestra targets with scoped activation handles, correct audible fields and reference-compatible ordering and ends. Track releases by actual handle/generation. Qualify or decline constructs exposing incompatible host or global timing.
- [X] T016 [US1] Implement mixed Score and Clips candidates, the musical-run token, crossing reservation/ready/missed outcomes, per-Track Follow Score / Playing Clip / Clips stopped, and staged single-Track transactions in `native/blue-engine/src/engine/RuntimeScoreSession.cpp` and `native/blue-engine/src/engine/RuntimeScoreClips.cpp`. Reserve all resources, release outgoing handles, suppress outgoing boundary onsets, then confirm post-block results. Map each boundary to its stock Score downbeat. Preserve unrelated voices, non-Track Score events and automation. Support the existing Score transport's seek/loop controls for a single overridden Track, retaining Clip phase and tagging Score releases. US3 extends this to pending groups and Clips-first transport.
- [X] T017 [US1] Separate musical Stop/natural completion from child teardown in `native/blue-engine/src/engine/CsoundEngine.cpp` and `packages/blue-app/src/main/engine-bridge.ts`. Make a parked shared host restartable with a fresh musical anchor and a continuous device clock. Verify the actual compiled ABI, qualified original-orchestra semantics, profile and backend readiness through the host from T015/T016 with hardware and null harnesses distinguished. Keep production eligibility disabled until the packaged output evidence in T046. Keep legacy session behavior/capabilities and real engine failures distinct.
- [X] T018 [US1] Implement the application default, saved-path overrides and atomic merge/validation in `packages/blue-app/src/shared/program-settings.ts`, `packages/blue-app/src/main/program-settings-store.ts` and `packages/blue-app/src/main/project-path.ts`. Enforce “The lifetime is `renderOnPlay` or `alwaysOn`. A missing default selects `renderOnPlay`.” Add both selections, override/inherit and pending/effective status to `packages/blue-app/src/renderer/components/settings/RealtimeRenderSettings.tsx`.
- [X] T019 [US1] Create `packages/blue-app/src/main/project-audio-coordinator.ts` and connect it in `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/clip-playback.ts`. Share startup across simultaneous requests, support quiet warm activation and cold first use, apply a pending policy only at a safe stop, and route the first Score handoff and Return through the existing bridge without restarting it.
- [X] T020 [US1] Define and validate shared transport intents/read/subscribe in `packages/blue-app/src/shared/clip-playback.ts`, `packages/blue-app/src/main/ipc/playback-runtime-ipc.ts` and `packages/blue-app/src/preload/preload.ts`. Preserve lossless IDs at IPC, reject stale document/audio generation/transport-run/admission revision, subscribe before hydrating and discard any older push or read result and expose applied, pending and failed outcomes to every client.
- [X] T021 [US1] Implement per-Track Return, immediate Return, cancel, source/eligibility label and Audio On/Off in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/clips/use-clip-playback.ts`, `packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx` and `packages/blue-app/src/renderer/stores/playback-store.ts`. Keep parked readiness distinct from transport and allow keyboard and popout operation.
- [X] T022 [US1] Run the US1 fixture through the normal UI and stock-CSD comparator in `packages/blue-app/src/main/shared-playback-parity.integration.test.ts`, with cancellation/rejection followed by a successful Return in both modes. Record the tested scope in `specs/129-shared-score-clips-playback/quickstart.md`.

## Phase 4 · US2 — return to a spanning audio part

**Priority P2.** Restore a file-backed Track at the sample, processing phase and fade belonging to the playhead. **Independent test.** Overlay and return to a long stem in both modes using Original, Sync and Re-Pitch. Match its complete output to disk, including cursor, seek, wrap and a shared source file.

### Verification

- [X] T023 [P] [US2] Create red source-frame tests for Return, Play from Cursor, Seek and wrap in `packages/blue-data/src/score/track/track-audio-playback.test.ts` using original and processed stems, differing source rates, reverse, mono/stereo, fades and the exclusive end. Enforce “A reader entry lies inside its half-open rendered span. Entry at the exclusive end produces no reader start.”
- [X] T024 [P] [US2] Reproduce the float32 error and test leases, changed sources, byte budgets, stale cache formats and Unicode paths in `packages/blue-app/src/main/clip-stretch-preparation.test.ts` at the native precision.

### Implementation and acceptance

- [X] T025 [US2] Carry explicit source/rendered entry, remaining interval, crop, processing state and authored fade phase through `packages/blue-data/src/score/audio/audio-clip-timing.ts`, `packages/blue-data/src/score/track/track-audio-playback.ts` and `packages/blue-data/src/blue-data/csd-audio-clip-score.ts`. Preserve the independent ordinary disk control.
- [X] T026 [US2] Implement native-precision private intermediates with format/version and byte-budget checks, reference-counted cleanup and original-only export in `packages/blue-app/src/main/clip-stretch-preparation.ts` and `packages/blue-app/src/main/clip-playback.ts`. Leave the active source intact when readiness or media verification fails.
- [X] T027 [US2] Use the explicit reader entry during Score dispatch and Clip entry in `native/blue-engine/src/engine/RuntimeScoreSession.cpp` and `native/blue-engine/src/engine/RuntimeScoreClips.cpp`. Reserve/prewarm eligible readers before their boundary and retire each reader after its release. A second Track using the same asset must keep its own phase.
- [X] T028 [US2] Expand `packages/blue-app/src/main/shared-playback-parity.integration.test.ts` for Original/Sync/Re-Pitch, reverse and pitch, mid-fade and range, seek/wrap/Return, multiple readers and a missing file in both modes. Replay one independently exported CSD from original media in a clean working directory with caches removed and compare every sample.

## Phase 5 · US3 — join Score, direct scenes and Return All

**Priority P2.** Start a loop, join the Score, direct multiple Tracks and return them together. **Independent test.** In both modes launch a Clip/Stop/Keep Playing scene, cancel or supersede a member, Return All and exercise seek/wrap. Confirm one shared frame for the remaining group and uninterrupted unrelated Tracks.

### Verification

- [X] T029 [P] [US3] Add native crossing tests in `native/blue-engine/tests/cpp/test_runtime_score_transport.cpp` for Clips-first, Join at the existing beat, Stop All and natural Score end, explicit bounds, seek precedence, normal wrap, meter changes at fixed tempo and simultaneous pending source changes.
- [X] T030 [P] [US3] Add independent renderer integration cases for scene/cancel/Track Stop, one-shot ending, Return All, None and Keep Playing in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx` and `packages/blue-app/src/renderer/browser/shared-playback.browser.test.tsx`. Include a stale detached request and a rejected scene during Score playback.

### Implementation and acceptance

- [X] T031 [US3] Implement separate Score participation and stream/clip phase in `native/blue-engine/src/engine/RuntimeScoreTransport.cpp` and `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Preserve running Clips across seek/wrap, cancel on explicit seek, apply due changes at the mapped crossing, stop only scoped voices and support the silent clock past Score end.
- [X] T032 [US3] Implement scene and Return All membership, immediate crossing reservation before asynchronous media, an explicit missed-crossing result, whole-group admission and effective-frame confirmation in `native/blue-engine/src/engine/RuntimeScoreClips.cpp` and `packages/blue-app/src/main/clip-playback.ts`. Preserve launch modes, individual durations, scoped cancellation/supersession, direct bin Stop, one-shot ending and a Keep Playing cell. An explicit Stop cell can silence a Follow Score Track.
- [X] T033 [US3] Expose Clips-first start, Join Score, Return All and scoped stop controls across `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`, `packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts` and `packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx`. Keep other Tracks, clock, meters and current scene indicators alive while they have an owner.
- [X] T034 [US3] Verify scene transactions, multiple Tracks sharing an instrument, Clips-first Join/Return, seek/wrap, cancellations and a media preparation that completes just after its reserved bar without deferring via `packages/blue-app/src/main/shared-playback-parity.integration.test.ts` in both modes. Assert applied frame, receipt order, keep/stop semantics and whole-performance audible equality.

## Phase 6 · US4 — slower-than-realtime and legacy workflows

**Priority P2.** Preserve silent editing, render-then-play, project history and legacy operation. **Independent test.** Cancel and replace a cold start, run a parked graph through Stop/Off, round-trip settings and project edits, play a zero-Track Set and render a slower-than-realtime project to completion.

### Verification

- [X] T035 [P] [US4] Add old/malformed preferences, stale settings drafts, save failure, Save As, Windows case/slash identities and unsaved/reopen coverage in `packages/blue-app/src/main/program-settings-store.test.ts` and `packages/blue-app/src/main/project-path.test.ts`. Check inheritance and no project dirty/history entry.
- [X] T036 [P] [US4] Add retained-versus-cold stress and slow-preparation cases in `packages/blue-app/src/main/project-replacement-flow.test.ts` and `packages/blue-app/src/main/engine-bridge.test.ts` for Stop, superseded startup, audio loss, project switch, fallback and competing exclusive Blue Live or audition.
- [X] T037 [P] [US4] Add committed edit→undo→redo checks in `packages/blue-app/src/main/project-history-runtime-patches.test.ts` for a sounding Clip, a masked Score phrase, Track deletion and a linked definition. Queue Return, then edit/Undo before the downbeat. Verify latest accepted content at the original crossing and all-or-none rejection when the new revision cannot be prepared. Compare canonical IDs, XML, dirty state, next-pass behavior and subsequent Return. Cover event-mode and audio-mode mute/solo.

### Implementation and acceptance

- [X] T038 [US4] Complete explicit device/last-use ownership, deferred policy changes, cancellable long preparation, device/quit cleanup and safe Save As publication in `packages/blue-app/src/main/project-audio-coordinator.ts` and `packages/blue-app/src/main/main.ts`. Honor natural tails, suppress automatic reopen after explicit Off and preserve a healthy session on preflight conflict.
- [X] T039 [US4] Reconcile accepted revisions and masks through `packages/blue-app/src/main/project-history-runtime-patches.ts`, `packages/blue-app/src/main/clip-playback.ts` and `native/blue-engine/src/engine/RuntimeScoreReconciliation.cpp`. Restoring an item by Undo must never replay a past launch. Scope mute, solo, edits, rejected revisions and release cleanup to the correct owner.
- [X] T040 [US4] Fence normal Score, legacy Blue Live, audition, external Play/Stop and offline commands through `packages/blue-app/src/main/main.ts`, `packages/blue-app/src/main/mcp-playback.ts`, `packages/blue-app/src/main/blue-live-engine.ts` and `packages/blue-app/src/main/render-freeze-coordinator.ts`. Park/release an idle shared graph for an explicit exclusive start and rearm only its current owner. Keep F9 and Shift+F9 behavior.
- [X] T041 [US4] Exercise a zero-Track saved Set, old sidecar, unsupported whole-CSD project, opt-out selection, edited range and intentionally slow disk render in `packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts`. Verify independent render/finish/play, duration and tail, and mode switching from each state. Record packaged results in `specs/129-shared-score-clips-playback/quickstart.md`.

## Phase 7 · Release qualification and documentation

Qualify the full release through normal entry points, precise offline evidence and controlled output hardware.

- [X] T042 [P] Make shared null-backend synth/audio/negative controls fail-required on all three stock-Csound platforms in `.github/workflows/audio-clip-correctness.yml`. Check the old interfaces and exact master, export only synthetic diagnostics, and keep ordinary correctness independent of wall-clock thresholds.
- [ ] T043 [P] Add the opt-in packaged device workload and counters in `packages/blue-app/src/main/shared-playback.performance.test.ts` and `scripts/run-performance-tests.mjs`, using a real driver timestamp/xrun observation adapter in `native/blue-engine/tests/cpp/shared_playback_device_probe.cpp` or a validated external driver trace aligned to the same native frames. Measure the device callback directly. Register the case count, actual device callback period and timestamp/xrun instrumentation, raw frame evidence and inconclusive conditions according to `docs/performance-testing.md`.
- [X] T044 [P] Document shipped controls, eligibility and the two lifetime policies in `docs/manual/clips.qmd`, `docs/manual/rendering.qmd` and `docs/manual/settings.qmd`. Cover per-Track/immediate/Return All, silent Stop All versus Transport Stop, legacy fallback, retained tails, local preference and slower-than-realtime disk rendering.
- [X] T045 Run all feature tests, normal browser suite, app main build, native integration, `pnpm test`, `pnpm lint`, manual build and package-input verification. Record build identifiers and results in `specs/129-shared-score-clips-playback/quickstart.md`. Compare docked/detached feedback and exercise the actual packaged entry points.
- [ ] T046 On packaged macOS arm64, Windows x64 and Linux x64 run `specs/129-shared-score-clips-playback/contracts/parity.md` at 44.1 and 48 kHz in each lifetime, eight passes per profile. Attach device/backend, buffer, deadlines, xruns, continuity, master null and clean-CSD replay evidence to `specs/129-shared-score-clips-playback/quickstart.md`. Advertise shared eligibility only for qualified combinations.

## Dependencies and execution order

- T001–T003 are independent. After T004 fixes the shared bytes, T005–T007 can run in parallel. T008 uses the baseline fixtures and event provenance. T009 supplies the observed master. T010 defines preflight checks and denial before a host is qualified. T017 adds actual compiled-session readiness after T015/T016. During implementation use an explicit qualification harness for the packaged output checks in T046.
- US1 is the first release increment. Its four independent regression suites can be authored together. Implement native admission/ownership before relying on new status in the bridge. Wire the actual engine setting and workbench controls before accepting T022.
- US2 and US3 build on the US1 performance. T023/T024 and T029/T030 can proceed in parallel. Serialize T027, T031 and T032 where they edit shared native session files. US2 uses the single-Track Score seek/loop controls delivered in T016. T031 adds the independent Clips-first and scene-group cases.
- US4's verification tasks can run after US1. Its cancellation, settings and fallback work can proceed alongside the other stories on disjoint files. Coordinate shared edits to the main coordinator, bridge and Clip controller. Complete all four stories before the packaged release run.
- T042–T044 have independent owners once the corresponding feature paths exist. T045 integrates their outputs. T046 uses packaged artifacts from T045. A passing hosted CI job supplies functional evidence. Physical-device qualification has its own verdict.

### Parallel examples by story

| Story | Independent assignments after prerequisites |
| --- | --- |
| US1 | T011 native voice ownership, T012 main lifecycle, T013 workbench feedback, T014 audio oracle. |
| US2 | T023 reader intervals and T024 native-precision file/lease validation. |
| US3 | T029 transport crossings and T030 scene/Return controls. |
| US4 | T035 settings/path identity, T036 competing sessions, T037 document history. |

## Implementation strategy and traceability

Deliver US1 in both modes before expanding the feature. Then qualify spanning audio, scene/transport operations and legacy/offline behavior through the same public entry points. Keep each intermediate build able to use its existing playback paths. Preserve current release settings until the shared profile is qualified.

| Requirements | Main implementation and acceptance |
| --- | --- |
| FR-001, FR-011, FR-012 · lifetime, Stop, persistence | T012, T017–T022, T035–T041, T045–T046 |
| FR-002, FR-003 · one graph, handoff and Return | T004–T010, T011–T022, T031–T034 |
| FR-004, FR-005 · scene, launch modes, clock, join and seek | T011, T016, T020–T021, T029–T034 |
| FR-006 · note and audio entry | T007–T010, T014–T016, T023–T028, T031 |
| FR-007 · pending/applied/fault and projection | T004–T006, T011–T014, T016–T021, T029–T034 |
| FR-008, FR-009 · editing, compatibility and offline rendering | T002, T010, T035–T041 |
| FR-010 · exact independent replay | T001–T003, T008–T009, T014–T016, T022, T028, T034, T041–T046 |

The MVP closes SC-001 for the qualified note workflow in both policy settings. SC-002 through SC-005 require the remaining audio, lifecycle and device qualification in the [acceptance guide](quickstart.md).

## Phase 8: Convergence

- [X] T047 Make a rolling Clip or mixed scene launch with **None** admit a ready shared binding for the first eligible block. Keep timed reservations on their original crossing and verify ready, late and failed launches over the normal app path, per FR-003/004 and US3/AC2 (contradicts).
- [X] T048 Make direct Stop on the sounding bin's current instance immediate on every launch grid. Keep the quantized Track Stop and verify that a stale bin cannot stop a replacement, per FR-004 and the workbench Stop scope (contradicts).
- [X] T049 Submit one scoped **Stop All Clips** operation that cancels pending starts and schedules launcher-owned Track stops. Preserve **Follow Score** for a Track whose only launcher involvement is a pending override. Exercise mixed groups at a single boundary, per FR-004/011 and US3/AC3 (contradicts).
- [X] T050 Include incoming legato note onsets rounded onto the same output block as the entry phase. Verify both Legato modes against Stock Csound with adjacent off-grid notes in the entry block, per FR-003/004 and the engine boundary contract (contradicts).
- [X] T051 Fence stale detached gestures and their asynchronous completions by the observed target Track intent in addition to document, transport and revision. Cover launch, stop, Return, cancel and unrelated Tracks, per FR-007 and the stale-request edge case (partial).
- [X] T052 Revalidate the active project revision before admitting a graph or Play that prepared across an edit or Undo. Reconcile or safely retry the current revision without starting an abandoned transport in either audio lifetime, per FR-001/008 and US4/AC1 (partial).
- [X] T053 Release a parked warm preparation if the effective lifetime becomes **Render on Play** before it completes. Retain explicit active use and release resources exactly once, per FR-001 and SC-004 (contradicts).
- [X] T054 Retire or safely prepare a new generation when settings change the effective device, driver or runtime. Test changes during preparation and while parked, and preserve the host for unrelated settings edits, per FR-011 and US4/AC2 (missing).
- [X] T055 Decline authored autonomous starts and unreproducible inputs before opening a shared graph, with a reason and established playback available. Cover a sound-producing global `alwayson`, time-derived random seed and a verified deterministic case, per FR-009/010 and US4/AC2 (contradicts).
- [X] T056 Route OSC and MCP transport actions through the active shared owner. Verify OSC Score Play joining a Clips-first run, authorized MCP Stop of that run, and unchanged legacy restart and access controls, per FR-005/011 and the workbench transport contract (partial).
- [X] T057 Display the reserved crossing, affected Track or asset, and actionable result for pending or rejected commands in docked and detached Clips views. Project status from current engine evidence and cover stale outcomes, per FR-007 and US1/AC4 (partial).
- [X] T058 Bound retained Clip bindings and instance bookkeeping over repeated launches and warm stops, including synth-only clips. Retain active, pending and releasing ownership through the native retirement fence and keep evidence independently bounded. Stress the negotiated limits without growing the graph indefinitely, per the plan's capacity decision and SC-004 (partial).

## Phase 9: Convergence

- [X] T059 Route AudioClip editor Launch and Stop through the current shared owner. Fence standalone Clips IPC from a rolling or parked shared graph, preserve valid legacy fallback, and verify editor Launch and exact-instance Stop with a real shared Score in both lifetimes, per FR-002/004/009 and US1/AC1 (contradicts).
- [X] T060 Reject Return to Score and Return All when the current committed project revision cannot be installed. Keep the existing Clip active on refusal, preserve accepted crossings for revisions that become ready in time, and verify failed-edit, Undo and ready-revision recovery with the real sidecar, per FR-008 and T039 (contradicts).
- [X] T061 Decline executable autonomous startup through `turnon` and equivalent untracked orchestra init scheduling. Verify that Always On remains silent and the ordinary Score path remains available for such authored projects, per FR-001/009/010 and US4/AC2 (contradicts).
- [X] T062 Require a qualified, preopened reader for every applicable shared publication and Clip launch. Reject over-budget, unsupported, unreadable or non-finite media atomically before it can fall through to performance-thread file I/O. Preserve existing sound and legacy streaming, and verify both admitted and denied requests over a real sidecar, per FR-006/009 and the prepared media plan decision (partial).
- [X] T063 Publish a terminal host fault and its effective frame even when it arrives after a command returned or while no command awaits a result. Retire the failed generation, present its recovery action, and verify fresh playback after correction with a synth-only real-sidecar failure, per FR-007/011 and US4/AC1 (contradicts).
- [X] T064 Make a standalone Track Stop harmless when playback is idle in either lifetime. Preserve meaningful rolling, pending cancellation and scene Stop behavior, and verify the docked and detached feedback omits errors for an idle action, per FR-004/007 and the workbench Stop contract (partial).

## Phase 10: Convergence

- [X] T065 Give unchanged Score PCM stable media identity across graph publications, independent of transport or Clip updates. Charge resident PCM once and distinguish a changed source before admitting it. Verify a large valid Score reader and an unrelated Clip launch over the real sidecar, per FR-004/006, US2/AC2 and the media revision contract (contradicts).
- [X] T066 Retire temporary Score audio leases after their replacement or removal once pending publications and native reader ownership allow cleanup. Cover a parked host, live playback, repeated edits and Undo without leaking files or releasing a lease another publication needs, per T026–T027 and the reader lifetime plan (partial).
- [X] T067 Report an affected Score row or Clip slot and the reason shared reader admission refused it. Explain capacity or invalid/unsupported media with an actionable reading of the result and preserve the current sound. Verify both startup and a rolling denial over the real sidecar, per FR-007/009 and US2/AC2 (partial).

## Phase 11: Convergence

- [X] T068 Honor a global Stop when a concurrent Score publication advances the revision of its captured run. Retry safely within that generation and run, report a failure if it cannot stop, and verify that a later run is unaffected, per FR-007/008/011 (contradicts).
- [X] T069 Keep managed Blue Live score delivery on IPC without enabling an unused Csound line reader. Preserve an explicitly configured line option and verify that the Windows runtime can perform the saved Set's submitted note, per FR-009 and US4/AC2 (contradicts).

## Playback regression

- [X] T070 Preserve the running Score or audition when a standalone Clip launch is refused. A failed or superseded launch may clean up only its own playback session. Verify that the transport continues after refusal and that the next valid launch can succeed, per FR-009 and US4.
- [X] T071 Clear all mixer readings when shared audio closes. Verify Render on Play Stop, Always On tail metering, Audio Off and a fresh start. Fence meter frames and cleanup to their originating session, per FR-002/011 and US4.
- [X] T072 Keep a committed mixer effect insertion silent in the Clips UI while the previous chain plays. Verify uninterrupted playback, Undo and Redo, actionable refusal for commands that need the edited Score, genuine engine error reporting, and adoption of the effect after reopening project audio, per FR-002/008 and the Spec 103 reconciliation contract.

## Phase 12: Convergence

- [x] T073 Suppress a late shared-launch retry notice once the user has launched the same bin or scene in standalone Clips. In Chromium, deliver the failed shared status, issue the standalone launch, then deliver the original shared refusal before standalone playback reports its result. Verify that an accepted retry stays quiet, a refused retry shows its own reason, and an unrelated bin or scene retains its notice, per FR-007 and the workbench launch contract (partial).
  - Chromium covers bin and scene retries, a retry from a detached panel, confirmed standalone playback, an unrelated launch, and a refused retry. The AudioClip editor tests cover both reply orders for Preview.
