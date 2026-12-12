# Tasks for standalone launcher controls and playback feedback

**Feature 127** · **Branch** `codex/clip-launcher` · [Specification](spec.md) · [Implementation plan](plan.md) · [Validation guide](quickstart.md)

Paths below are relative to the repository root. A parallel marker applies only once the stated phase prerequisites are complete. Each story starts with checks that reproduce its missing behavior.

## Phase 1 · Setup

- [x] T001 Establish the test revision, available stock Csound runtime and current v5 behavior for first launch, immediate bin Stop, scene Stop/Keep Playing and reattach. Record the baseline in `specs/127-launcher-controls-feedback/quickstart.md`.

## Phase 2 · Shared document and performance identity

- [x] T002 Define and validate the document session, opaque performance handle and monotonic view sequence in `packages/blue-app/src/shared/clip-playback.ts`. Preserve the existing typed commands and status read. Cover malformed or extra fields and stale handles in a focused `packages/blue-app/src/shared/clip-playback.test.ts`.
- [x] T003 Issue a provisional handle while first launch prepares, bind it to the admitted native owner, and invalidate it on failed start, teardown, project switch or supersession in `packages/blue-app/src/main/clip-playback.ts`. Verify these lifetimes and an idle stop in `packages/blue-app/src/main/clip-playback.test.ts`.
- [x] T004 Deliver ordered reset, initial read and push through `packages/blue-app/src/main/main.ts`, `packages/blue-app/src/preload/preload.ts` and `packages/blue-app/src/renderer/types/global.d.ts`. Update `packages/blue-app/src/renderer/components/workbench/panels/clips/use-clip-playback.ts` so a late initial answer or previous session cannot overwrite a newer push. Cover close/reattach in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`.

## Phase 3 · US1 · Stop Tracks and keep the clock (P1, MVP)

**Independent acceptance.** With one-bar drums and four-bar bass, stop/cancel the drums from either window. Stop All, wait two silent bars and relaunch on the same clock. Exercise None, a changing meter and ordinary Transport Stop.

- [x] T005 [P] [US1] Exercise grouped/individual stop, repeated stop, changed grid before Stop All, cancel on both sides of the boundary, conditional queue cancellation, common instrument and silent-clock relaunch in `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp`.
- [x] T006 [P] [US1] Add controlled command-queue cases for first preparation, older queued launches, an intersecting multi-Track scene, stale owner/token, failed new launch and lease disposal in `packages/blue-app/src/main/clip-playback.test.ts`. Assert accepted unrelated Tracks survive.
- [x] T007 [P] [US1] Exercise named Track Stop, Stop All and Cancel by keyboard from docked and detached grids in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`. Cover focus independent of cell selection, pending feedback and direct-bin Stop.
- [x] T008 [P] [US1] Add a stock Csound two-Track test in `native/blue-engine/tests/cpp/test_csound_integration.cpp` with distinct note pitches or channels sharing one instrument. Verify scoped release, continuous bass phase, silent bars and the next attack.
- [x] T009 [US1] Add discriminated Track/all/cancel requests and validators in `packages/blue-app/src/shared/clip-playback.ts`. Validate the observed document, positive instance/stop revision, performance and stable group/Track target. An expired cancel is harmless.
- [x] T010 [US1] Register target Tracks at command receipt and cancel superseded pending starts in `packages/blue-app/src/main/clip-playback.ts`. Abort an unpublished intersecting scene as one unit, safely dispose of abandoned preparations and settle already-submitted publications before proceeding.
- [x] T011 [US1] Publish the scoped v5 full set in `packages/blue-app/src/main/clip-playback.ts`. Capture meter/grid, mark queued or started targets for native resolution, omit targets for None, coalesce repeats, replace individual stops on a new Stop All and cancel only the matching token. Preserve an empty established owner and the existing full Transport Stop.
- [x] T012 [US1] Wire accessible header/global controls, pending-stop text and per-Track cancellation in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/clips/use-clip-playback.ts`. Run the US1 checks with v5-only status before enabling enhanced feedback.

## Phase 4 · US2 · Show what is sounding (P2)

**Independent acceptance.** Run one- and four-bar loops through all three launch modes. Observe an incoming/outgoing pair, a mixed scene, a mid-loop edit and a one-shot end. At the same engine frame, compare the grid and bin editor to marked reference audio within 64 output frames at both sample rates.

- [x] T013 [P] [US2] Add enhanced and unchanged v5 vectors to `native/blue-engine/tests/fixtures/runtime-score-wire.tsv`. Check framing, empty/queued/playing/stopping, malformed/duplicate rows, count limits, stale owners and byte-exact legacy responses in `native/blue-engine/tests/cpp/test_runtime_score_protocol.cpp` and `packages/blue-engine-client/tests/protocol.test.ts`.
- [x] T014 [P] [US2] Assert audible revision and phase at wrap, unequal cycles, expired legato entry, one-shot end, rest/empty loop, queued stop/cancel and bounded 128-instance capture in `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp`.
- [x] T015 [P] [US2] Test negotiated polling, poll overlap, missed samples, identical membership with advancing frames, stale-owner rejection and both capability versions in `packages/blue-app/src/main/engine-bridge.test.ts` and `packages/blue-engine-client/tests/engine-client.test.ts`.
- [x] T016 [P] [US2] Add docked/detached, same-bin retrigger, mixed/one/silent origin, delayed status and deterministic animation/render-count tests in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`. Cover audible revision, cursor/zoom independence, relink, reverse, silent EOF and teardown in `packages/blue-app/src/renderer/tests/audioclip-score-object-editor.test.tsx`.
- [x] T017 [P] [US2] Compare reported positions to synthetic audible markers at 44,100 and 48,000 Hz in `native/blue-engine/tests/cpp/test_csound_integration.cpp` and `packages/blue-app/src/main/clip-playback-sync.integration.test.ts`. Include all launch modes, both loop lengths, a loop edit, source-rate conversion and prepared excerpts. Require agreement within one 64-frame control block at a common observation frame.
- [x] T018 [US2] Tag newly prepared cycle content, retain the tag when reused, and capture the playing cursor's actual revision, phase, duration and stop pair in `native/blue-engine/src/engine/RuntimeScoreClips.cpp`, `native/blue-engine/src/engine/RuntimeScoreSession.h` and `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Use the existing fixed-capacity status exchange with no new render-thread allocation or lock.
- [x] T019 [US2] Add capability `runtime-score-clips-feedback-v1` and query `0x35` at the existing Csound engine/IPC boundary in `native/blue-engine/src/protocol/Protocol.h`, `native/blue-engine/src/protocol/Capabilities.cpp`, `native/blue-engine/src/protocol/RuntimeScoreProtocol.cpp`, `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/src/ipc/ZmqHandler.cpp`. Verify legacy negotiation and new capability advertisement in `native/blue-engine/tests/cpp/test_engine_capabilities.cpp`.
- [x] T020 [US2] Implement the strict client/codec and optional operation in `packages/blue-engine-client/src/protocol.ts`, `packages/blue-engine-client/src/runtime-score-protocol.ts`, `packages/blue-engine-client/src/capabilities.ts` and `packages/blue-engine-client/src/engine-client.ts`. Enforce at most 128 unique positive IDs, 35 + 49 × count bytes, zero timing for queued rows, paired stop fields and `0 <= phaseFrames < cycleFrames` for sounding rows. Retain strict v5 decoding.
- [x] T021 [US2] Use one negotiated regular poll per owner in `packages/blue-app/src/main/engine-bridge.ts`. Broadcast fresh observation sequences, stale/unavailable and terminal outcomes. Keep bounded command confirmation and basic v5 membership. Add precise-versus-unavailable timing to `packages/blue-app/src/shared/clip-playback.ts`.
- [x] T022 [US2] Retain source, origin and verified media mapping by instance and audible revision in `packages/blue-app/src/main/clip-playback.ts`. Join confirmed active/queued IDs and project mixed contributors from active sources. Retire unused display mappings and keep published media leases through engine teardown. Test edit, commit→undo→redo at wrap, multiple pending replacements and file lifetime in `packages/blue-app/src/main/clip-playback.test.ts`.
- [x] T023 [US2] Implement bounded projection in `packages/blue-app/src/renderer/components/workbench/panels/clips/use-clip-playback.ts`, `packages/blue-app/src/renderer/components/workbench/panels/clips/ClipBin.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`. Share one subscription and at most one visible animation loop per window, mark stale at two missed 250 ms samples, clamp at unconfirmed boundaries and expose accessible transitions/scene contributors.
- [x] T024 [US2] Carry the sounding bin source into `packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectEditorPanel.tsx`. Map output phase to verified original frame bounds in `packages/blue-app/src/shared/project-editor/audio-clip-playback-clock.ts`, using actual prepared length, reverse last-frame rule and legacy offset/EOF/wrap behavior.
- [x] T025 [US2] Draw the separate transient head in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx`. Preserve the edit cursor and zoom. Hide a mismatched media identity, invalid position or stale anchor. Run US2 acceptance with enhanced and legacy status.

## Phase 5 · US3 · Explain eligibility before launch (P2)

**Independent acceptance.** Browse the six example bins with no automatic checks or announcements. Use Check Playback on each bin and on a mixed scene while another scene plays. Confirm Project Messages names each affected target and remedy, a check after relinking uses the new location, late answers are discarded and final admission remains atomic.

- [x] T026 [P] [US3] Test source/processor/profile rules, canonical linked and cyclic Instances, malformed numeric scores, enabled Arrangement assignment fallbacks and outstanding compiler-only checks in `packages/blue-data/src/clips/clip-playback.test.ts`.
- [x] T027 [P] [US3] Test scoped file/header reads, duplicate file coalescing, missing versus unreadable media, bin anchors, relink/Save As, and a failed final scene admission preserving unrelated sound in `packages/blue-app/src/main/clip-playback.test.ts`. Assert inspection creates no preparation, engine, script or history call.
- [x] T028 [P] [US3] Test all six example assessments, mixed scene reasons, late reads after selection/project/revision changes and docked/detached inspection in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`.
- [x] T029 [US3] Expose shared, non-executing source/profile/ownership rules in `packages/blue-data/src/clips/clip-playback.ts`. Apply the actual numeric instrument override/fallback and Instance-chain rules. Reserve uncertain emitted instruments, generator outcomes and final event bounds for normal launch admission.
- [x] T030 [US3] Resolve only the requested bin or occupied scene cells from the canonical document, coalesce and cancel bounded file checks, and return target-specific reasons in `packages/blue-app/src/main/clip-playback.ts`. Reuse the path/metadata behavior in `packages/blue-app/src/main/clip-media-paths.ts`, `packages/blue-app/src/main/audio-file-metadata.ts` and `packages/blue-app/src/main/audio-layout-preflight.ts`.
- [x] T031 [US3] Add the strict read-only eligibility request/result to `packages/blue-app/src/shared/clip-playback.ts`, `packages/blue-app/src/main/main.ts`, `packages/blue-app/src/preload/preload.ts` and `packages/blue-app/src/renderer/types/global.d.ts`. Validate session, revision, scene/bin target and current media anchor. Keep these reads independent of engine availability.
- [x] T032 [US3] Offer Check Playback on standalone occupied bins and scenes in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`. Show requested reports and remedies in Output → Project Messages. Keep passive navigation and editing free of diagnostic banners and announcements. Discard superseded checks on revision, file, selection, project, playback-owner or window changes.

## Phase 6 · Compatibility, verification and handoff

- [x] T033 [P] Verify zero history/dirty/XML changes for transient controls and inspections and preserved history/stable identities for an authored clip edit, undo and redo in `packages/blue-app/src/main/project-history-roundtrip.test.ts`. Use existing Blue Live/Clips and legacy project compatibility fixtures in `packages/blue-data/src/migration/project-xml-compatibility.test.ts`.
- [x] T034 [P] Document Track Stop, Stop All, cancellation, phase and source heads, mixed scenes, eligibility and older-engine feedback in `docs/manual/clips.qmd`.
- [x] T035 Run the compatibility matrix, workspace checks, docked/floated desktop scenarios and stock acoustic checks on macOS, Windows and Linux. Record exact revisions, rates, skips and results in `specs/127-launcher-controls-feedback/quickstart.md`. Retain deterministic workloads in ordinary CI via `.github/workflows/audio-clip-correctness.yml`. Use `docs/performance-testing.md` only for optional measured-speed claims.

## Dependencies and parallel work

- T001 → T002–T004 establishes identity and attach ordering. US1 can ship after T005–T012 and its acoustic/keyboard checks on a v5 engine.
- US1 parallel example: T005, T006, T007 and T008 use independent native, controller, browser and acoustic fixtures. Implement the control paths after these expectations are in place.
- US2 parallel example: T013–T017 cover wire, native cursor, bridge, browser/editor and acoustic fixtures independently. Implement the native and client sides against the same vectors, then integrate the bridge, grid and editor. US2 uses US1's pending-stop projection.
- US3 parallel example: after the shared foundation, T026–T028 can be written in parallel and T029 can proceed without a new native build. Sequence any US1/US2/US3 changes to the same controller or browser suite to avoid overlapping edits.
- Deliver the scoped-control MVP first, then enhanced feedback and eligibility. T033 and T034 can run together after their story behavior is available. T035 verifies the combined result.

## Requirement coverage

| Scope | Requirements | Acceptance | Tasks |
| --- | --- | --- | --- |
| Scoped controls and timing | FR-001–FR-005 | SC-001–SC-003, SC-005 | T005–T012 |
| Playback state, scene and editor | FR-006–FR-009 | SC-003–SC-005 | T013–T025 |
| Eligibility and admission | FR-010–FR-011 | SC-006 | T026–T032 |
| Ownership, compatibility and history | FR-012–FR-013 | SC-007 | T002–T004, T021–T022, T031–T035 |

## Phase 7: Convergence

- [X] T036 CRITICAL: Validate the complete eligibility result at the preload/renderer boundary, including its target, media anchor, status, reasons and remedies, and cover malformed replies and normal results per Constitution III, FR-010 and T031 (missing).
- [X] T037 Capture the stop grid and meter at valid request receipt, preserve an already pending Track or same-coverage Stop All boundary even after switching to None, and reject stale request side effects while preserving superseding Stop All behavior. Reproduce with a blocked earlier publication and changed grid per FR-002, FR-004 and US1/AC2 (contradicts).
- [X] T038 Preserve independently requested work through cancellation of a first provisional launch and restrict direct bin Stop/cancel to its intended bin or atomic unpublished scene. Cover unrelated queued requests bearing the actual UI-issued provisional handle and a late bin cancel during a different bin's preparation per FR-003, FR-011 and US1/AC4 (contradicts).
- [X] T039 Bind deferred grid launch, stop and cancellation gestures to the project, performance and target observed at the gesture, and discard obsolete actions/errors after a switch, teardown or window close. Exercise a delayed slot operation in docked and detached views per FR-012 and SC-007 (partial).
- [X] T040 Preserve native observation freshness and phase through delayed initial reads, later host-window attachment, suspension and non-timing status changes. Prove two views agree at a common frame and stale observations cannot restart animation or reveal an editor head until fresh timing arrives per FR-007, FR-009, SC-004 and T023 (partial).
- [X] T041 Map legacy prepared playback against the actual derivative duration and original frame bounds, including reverse last frame, differing sample rates, offset, loop and silent EOF. Test against the real reader and the editor's bounded frame range per FR-009, US2/AC4 and T024 (contradicts).
- [X] T042 Fence eligibility work by the original media anchor through header reads and completion, and cancel superseded work on navigation, close and project or anchor change without cancelling another view's independent assessment. Exercise Save As during a header read and independent docked/floated inspection per FR-010, FR-012, T030 and T031 (partial).
- [X] T043 Complete T035 on the implemented revision with actual enhanced/v5 compatibility in both directions, built docked/floated interaction, and stock Csound acoustic results on macOS, Windows and Linux. Record exact artifacts, rates, skips and results in quickstart.md and resolve any evidenced compatibility defects per T035, SC-001–SC-007 and plan release validation (partial).

## Phase 8: Convergence

- [X] T044 CRITICAL: Build distributed engines with the stock Csound 7 plugin SDK and verify the staged or packaged executable reports an available Runtime Score host on each distribution platform. For an older or custom engine explicitly reporting an unavailable voice host, give an actionable Clips diagnostic before submitting the startup orchestra. Preserve ordinary Score, Blue Live, offline authoring and Clips-capable v5 engines. Cover these cases per US1/AC1, FR-005, FR-012 and T035/T043 (contradicts).
- [X] T045 Match pre-launch media inspection to the selected readers' launch checks. Cover an ordinary stereo WAVE_FORMAT_EXTENSIBLE PCM recording that Csound can stream and bounded/prepared readers that require stricter sample verification. Preserve targeted reads and deduplicate aliases per FR-010, FR-011, T030 and US3/AC1 (contradicts).
- [X] T046 Keep absolute recording paths and private derivative identities out of renderer eligibility reasons and remedies. Use a safe display name or the stable bin and Track, and test absolute native paths, including Windows forms, and file URLs per FR-010, T031 and the workbench eligibility contract (partial).

## Phase 9: Convergence

- [X] T047 Compile the new launcher host tests as part of the normal workspace build on the repository’s ES2022 target. Correct unsupported array/promise calls, PCM channel types, command union narrowing, Track lookup and incomplete host fixtures while retaining the regression and acoustic assertions. Verify `tsconfig.host-tests.json` and the full workspace build per T035, T043 and plan release validation (partial).

## Phase 10: Convergence

- [X] T048 Qualify the existing BlueX7 reference render with the stock Csound 7 binaries now installed in distribution CI. Compare the unchanged orchestra and score against accepted PCM on Linux and Windows, retain meaningful numerical and exact-render regression coverage, and record the observed differences. Verify that the normal package checks pass with Csound installed per T035, T044 and plan release validation (partial).

## Phase 11: Convergence

- [X] T049 Preserve ordinary Score timing when qualifying Runtime Score with the installed stock Csound 7 runtime. Reproduce the whole-CSD onsets for conflicting and matching project/global tempo statements, retain the audible one-control-block comparison for every admitted case, and preserve standalone Clips and historical CSD behavior. Verify the affected acoustic tests and distribution workspace checks per T035, T043, T044 and plan release validation (partial).

## Phase 12: Convergence

- [X] T050 Restore the normal authorized sine-wave WAV render in the Windows distribution suite using stock Csound 7.0.0 and the verified staging handle. Preserve the output format, cancellation and publication checks. Verify real samples and packaged engine behavior on the Windows runner per T035, T043, T044 and plan release validation (partial).
