# Tasks: Shared Machine playback and ScoreObject audition

**Input** [Plan](plan.md), [spec](spec.md), [research](research.md), [data model](data-model.md), [desktop](contracts/desktop.md), [generation](contracts/generation.md), [engine](contracts/engine.md) and [quickstart](quickstart.md).

**Verification** Reproduce current failures before each change where supported. Keep the fixtures and negative cases in ordinary CI. Run each story's independent test before enabling its capability.

## Format and paths

IDs follow execution order. [P] marks tasks safe to run together in the same verification group after preceding prerequisites. [USn] maps to the story in the spec. Paths are repository-relative. “Create” identifies a new file. Follow the package guidance and public API documentation rules.

## Phase 1: Setup

**Purpose** Establish repeatable observations before changing playback.

- [X] T001 Record baseline versions, stock 7.0/7.1 prerequisites, working test commands and a license/header inventory for each affected scope in `specs/134-shared-machine-playback/evidence.md` (create) following `specs/134-shared-machine-playback/quickstart.md` and `LICENSING.md`.
- [X] T002 [P] Create original deterministic fixtures in `packages/blue-data/src/score/shared-machine-fixtures.test-support.ts` for muted nested phrases, ramps, mixed targets, linked Instances and both placement kinds. Supply ordinary selected render and CSD oracles without evaluating unselected scripts.
- [X] T003 [P] Record Java reference behavior and loader/writer evidence, legacy Sound and ObjectBuilder forms, Live insertion restrictions and the explicit handoff divergence in `specs/134-shared-machine-playback/research.md`. Verify against `packages/blue-data/src/sound-objects/machine-xml.test.ts` and `packages/blue-data/src/live/live-object.test.ts`.

**Checkpoint** The baseline reproduces the exclusive audition and Machine rejections. Existing ordinary renders are preserved for comparison.

## Phase 2: Foundational contracts and ownership

**Purpose** Block all stories until both peers agree on preparation, identity, adoption and retirement. Leave new capabilities disabled here.

- [X] T004 Freeze the three command layouts, byte lengths, bad input vectors, operation tags, numeric bounds and outcome ordering in `specs/134-shared-machine-playback/contracts/engine.md` and create `native/blue-engine/tests/fixtures/shared-transactions-v1.tsv`. Include expired reads, unknown sections and the existing owner encoding.
- [X] T005 [P] Exercise golden packets, stale owners, version skew, duplicate IDs and no unsupported sends in `packages/blue-engine-client/tests/protocol.test.ts` and `packages/blue-engine-client/tests/capabilities.test.ts`.
- [X] T006 [P] Read the same vectors and assert malformed requests have no side effects in `native/blue-engine/tests/cpp/test_runtime_score_protocol.cpp` and `native/blue-engine/tests/cpp/test_engine_capabilities.cpp`.
- [X] T007 [P] Test permitted workbench senders, invalid IDs, reset races, cross-document attempts and late replies in `packages/blue-app/src/main/ipc/playback-runtime-ipc.test.ts`. “Document, session, generation and request are required. Request IDs increase within a session and are never reused.”
- [X] T008 [P] Inject failed partial startup, repeated close failure, media retention, retry and fresh acquisition in `packages/blue-app/src/main/project-audio-coordinator.test.ts`. “Only confirmed retirement or successful host close frees admitted media. A failed close blocks replacement.”
- [X] T009 Implement feature identifiers, strict stage/decide/read codecs and typed client calls in `packages/blue-engine-client/src/capabilities.ts`, `packages/blue-engine-client/src/protocol.ts`, `packages/blue-engine-client/src/runtime-score-shared-protocol.ts`, `packages/blue-engine-client/src/engine-client.ts` and `packages/blue-engine-client/src/index.ts`. Test response ordering and disconnect via `packages/blue-engine-client/tests/engine-client.test.ts`.
- [X] T010 Mirror declarations, feature checks and validated decoding in `native/blue-engine/src/protocol/Protocol.h`, `native/blue-engine/src/protocol/Capabilities.h`, `native/blue-engine/src/protocol/Capabilities.cpp` and `native/blue-engine/src/protocol/RuntimeScoreProtocol.cpp`. Connect `native/blue-engine/src/ipc/ZmqHandler.cpp` with unavailable responses until the responsible path is ready.
- [X] T011 Create `native/blue-engine/src/engine/SharedPlaybackTransaction.h` for bounded candidates, dependencies, cancellation/claim states and terminal receipts. Integrate queue, snapshot resync, resource counters and non-performer retirement with `native/blue-engine/src/engine/RuntimeScoreSession.h` and `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Exercise cancellation before and after claim in `native/blue-engine/tests/cpp/test_runtime_score_publication.cpp`.
- [X] T012 Define serializable request, status and failure types in `packages/blue-app/src/shared/project-performance.ts`. Wire typed preload, declarations, sender validation and legacy boolean mapping through `packages/blue-app/src/preload/preload.ts`, `packages/blue-app/src/renderer/types/global.d.ts`, `packages/blue-app/src/main/ipc/playback-runtime-ipc.ts` and `packages/blue-app/src/main/main.ts`.
- [X] T013 Bind scoped uses, request sequencing, cancellation after awaits, terminal disposal retry and receipt-based media retirement in `packages/blue-app/src/main/project-audio-coordinator.ts`, `packages/blue-app/src/main/engine-bridge.ts` and `packages/blue-app/src/main/shared-project-playback.ts`. Preserve startup rollback and exactly-once capture finalization.

**Checkpoint** Both peers pass identical contract vectors. No new operation is advertised on an unready or old host.

## Phase 3: User Story 1 — Audition a selection (P1, MVP)

**Goal** Replace sequenced playback after successful preparation on one powered host. Covers FR-001–007 and FR-015.

**Independent test** Audition two muted Piano Rolls four beats apart from idle, playing, paused and previewing. Hold MIDI and delay over a due Clip launch and return. Check SC-001, SC-002 and SC-005 without Machines.

### Verification for User Story 1

- [X] T014 [P] [US1] Extend `packages/blue-data/src/score/audition-project.test.ts` for nested Tracks, muted layers, ancestor plus child, stale IDs, silent valid ranges, overhang, tempo changes and exactly one tail. “A selection contains unique, nonblank, current timeline IDs. Its start and end are finite beats with 0 ≤ start < end. Tail is 0–60 seconds.”
- [X] T015 [P] [US1] In `native/blue-engine/tests/cpp/test_runtime_score_transport.cpp` and `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp` cover same-frame old attacks, returns, queued refreshes, capacity with prior releases, changing project revision, Stop versus takeover and natural park. “At most one audition is pending and one is sounding. A run token identifies exactly one accepted start.”
- [X] T016 [P] [US1] In `packages/blue-app/src/main/audition-score-objects.test.ts` exercise slow preparation, newer requests, failed media, cold startup without unrelated generators, library session isolation, exclusive cancellation and legacy peer refusal using fake hosts.
- [X] T017 [P] [US1] Test patch flush, delayed status, late rejection, replacement, selection and anchor preservation and main/detached status in `packages/blue-app/src/renderer/tests/playback-store.test.ts` and `packages/blue-app/src/renderer/browser/shared-playback.browser.test.tsx`.
- [X] T018 [P] [US1] Create `packages/blue-app/src/main/shared-audition.integration.test.ts` for both startup orders and lifetimes, cold variable-tempo selection, selected CSD timing, held inputs, wet tail, project edits during preview, rollback, close and 100 replacements with final lease counts.

### Implementation for User Story 1

- [X] T019 [US1] Generalize detached geometry in `packages/blue-data/src/score/audition-project.ts` and nested target resolution in `packages/blue-app/src/shared/project-editor/snapshot-score.ts` and `packages/blue-app/src/shared/project-editor/snapshot-score-editor.ts`. Preserve stable original Track routing and original sibling extents while isolating selected content.
- [X] T020 [US1] Create `packages/blue-data/src/score/shared-audition.ts` and expose it through `packages/blue-data/src/index.ts`. Prepare selected events, reader inventory, tempo-integrated endpoint times, leading silence and automation separately from the project revision in `packages/blue-data/src/score/runtime-score.ts`. Document units and failures.
- [X] T021 [US1] Implement separate staged preview and return revisions, trial capacity, preview tempo conversion and tail completion in `native/blue-engine/src/engine/RuntimeScoreTransport.cpp` and `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp`. Order terminal actions, cancellation and takeover before old attack collection.
- [X] T022 [US1] Bind exact sequenced release, cancellation of queued Clip groups and no-panic input continuity in `native/blue-engine/src/engine/RuntimeScoreClips.cpp`, `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/src/csound/RuntimeScoreHost.cpp`. Verify frame order against `native/blue-engine/tests/cpp/test_shared_playback_capture.cpp` before enabling audition in `native/blue-engine/src/protocol/Capabilities.cpp`.
- [X] T023 [US1] Create `packages/blue-app/src/main/shared-audition.ts` to own capture, validation, cold selected-only acquisition, stale result disposal and accepted run retirement. Connect `packages/blue-app/src/main/shared-project-playback.ts` so project updates and preview progress never overwrite each other and Play restores the current anchor.
- [X] T024 [US1] Route menu, library preview and editor requests via `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/audition-score-objects.ts`. Revalidate after explicit idle-only exclusive confirmation. Preserve disk/freeze exclusion and return lifetime after fallback.
- [X] T025 [US1] Keep separate pending and sounding states in `packages/blue-app/src/renderer/stores/playback-store.ts` and `packages/blue-app/src/renderer/hooks/use-shared-playback.ts`. Integrate menu availability and transport commands in `packages/blue-app/src/renderer/stores/workbench-store.ts` and `packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts`. Present pending and active state and appropriate controls in `packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx` without clearing a working clock.
- [X] T026 [US1] Run scenarios 1, 2 and 7 in `specs/134-shared-machine-playback/quickstart.md` and record one-host audio, timing, stale-command and retirement results in `specs/134-shared-machine-playback/evidence.md`.

**Checkpoint** The audition MVP works with existing shared material. Unsupported selections preserve the performance.

## Phase 4: User Story 2 — Score Machines (P1)

**Goal** Generate ordinary Machine events once and reconcile their edits. Covers FR-008, FR-012, FR-015–016 and FR-019.

**Independent test** Compare note text and scripted Machines on both placement kinds against ordinary renders, then insert, move and remove a future phrase during playback. Check SC-003/004/007.

### Verification for User Story 2

- [X] T027 [P] [US2] Add runtime, inactive-payload, script side-effect counts, normal Track assignment, nested Instance and unsupported final event cases to `packages/blue-data/src/score/runtime-score.test.ts`. “Mode is SCORE, AUDIO or BOTH. A generated source is CSOUND_SCORE or SCRIPT. Script language is JAVASCRIPT, PYTHON, CLOJURE or EXTERNAL.”
- [X] T028 [P] [US2] Verify script language parity, execution permissions, missing runtime, timeout, delayed results, Unicode, Windows identity and embedded path escaping in `packages/blue-app/src/main/csd-generation.test.ts` using injected host services.
- [X] T029 [P] [US2] Create `packages/blue-app/src/main/shared-machine.integration.test.ts` with both startup orders, unaffected live inputs, seek, reader extension, active edit acceptance, failed replacement and recovery. Include Play first on a zero-Track project.
- [X] T030 [P] [US2] Pin project and standalone canonical save, historical defaults, inactive fields, alias conflicts, malformed input and stable linked IDs in `packages/blue-data/src/sound-objects/legacy-machine-adapters.test.ts` and `packages/blue-data/src/sound-objects/machine-xml.test.ts`.

### Implementation for User Story 2

- [X] T031 [US2] Add recursive active-path discovery, cycle guards, async generation and final event qualification in `packages/blue-data/src/score/runtime-score.ts` and `packages/blue-data/src/blue-data/csd-policy.ts`. Avoid rejecting unused private code and preserve existing ordinary CSD behavior.
- [X] T032 [US2] Extend `packages/blue-data/src/score/runtime-score-provenance.ts` with evaluation-scoped raw output, clone-on-process, stable repeat identity and surrogate remapping on reuse. “Event identity includes placement, repeat path and source row. Target kind is ordinary or self. Only self carries an occurrence reference.”
- [X] T033 [US2] Supply existing script contexts, Java and external execution policies, timeout, cancellation and cleanup via `packages/blue-app/src/main/csd-generation.ts` and `packages/blue-app/src/main/shared-project-playback.ts`. Qualify before Live-only or whole-Score selection and avoid implicit re-execution on fallback.
- [X] T034 [US2] Reconcile add, move, mode change and delete ahead of playback with stable events in `packages/blue-app/src/main/project-runtime-reconciliation.ts` and `native/blue-engine/src/engine/RuntimeScoreReconciliation.cpp`. Preserve the previous valid Score and accepted preview across failure.
- [X] T035 [US2] Run scenario 3 and the compatibility cases in `specs/134-shared-machine-playback/quickstart.md`. Record generated event counts, entry order, failed dependency and recovered future edits in `specs/134-shared-machine-playback/evidence.md`.

**Checkpoint** Both startup orders and selected audition can play Score Machines without private compilation.

## Phase 5: User Story 3 — Audio and Both Machines (P1)

**Goal** Publish private sounds and timing with their dependent notes. Covers FR-009–011 and FR-015.

**Independent test** Compare overlapping Instances on separate Tracks, scaled repeats, two self notes plus an ordinary note, seek, silent output and failed private replacement with an ordinary render. Check SC-003/005.

### Verification for User Story 3

- [X] T036 [P] [US3] Extend `packages/blue-data/src/sound-objects/machine.test.ts` and `packages/blue-data/src/sound-objects/sound-occurrences.test.ts` for numeric collisions, processor retargeting, inactive code, all-ordinary output, Java reconstruction and clipped envelopes. “Each occurrence has one owner, route and finite origin with positive finite span. Every surviving self note resolves to exactly one occurrence.”
- [X] T037 [P] [US3] Prove ordered staging, slot exhaustion, repeated compatible definitions, failure of a later member, unsafe initialization and old release on 7.0 and 7.1 in `native/blue-engine/tests/cpp/test_orchestra_revision.cpp` and `native/blue-engine/tests/cpp/test_orchestra_order.cpp`.
- [X] T038 [P] [US3] Add missing bindings, wrong dependency revisions, broken curves and stale retirement cases in `packages/blue-engine-client/tests/engine-client.test.ts` and `native/blue-engine/tests/cpp/test_runtime_score_protocol.cpp`.
- [X] T039 [P] [US3] Extend `packages/blue-app/src/main/shared-machine.integration.test.ts` with dry stem and event comparisons, overlapping linked Instances, independent phase, no duplicate automatic attack, wrong-route rejection and recovery with the prior revision audible.

### Implementation for User Story 3

- [X] T040 [US3] Collect deferred private occurrences at final range selection in `packages/blue-data/src/sound-objects/sound-occurrences.ts`, `packages/blue-data/src/sound-objects/machine.ts` and `packages/blue-data/src/sound-objects/instance.ts`. Distinguish Audio follow-note phase from Both full-span phase. Preserve ordinary rendering via `packages/blue-data/src/blue-data-csd-score-resources.test.ts`.
- [X] T041 [US3] Create `packages/blue-data/src/blue-data/shared-machine-plan.ts` to derive immutable expanded definitions, dependency signatures, occurrence curves, parameter schemas, Track destinations and diagnostics. Integrate `packages/blue-data/src/blue-data/csd-policy.ts` without adding mutable private resources to the fixed startup signature.
- [X] T042 [US3] Implement bounded grouped slot reservation, compatible definition reuse, startup-only dependency classification, safe 7.0 parking, cancellation and rollback in `native/blue-engine/src/csound/StockOrchestraRevision.cpp` and `native/blue-engine/src/engine/OrchestraRevisionPublication.cpp`. Reject irreversible initialization before touching running audio.
- [X] T043 [US3] Bind occurrence contexts and automation to exact activations in `native/blue-engine/src/csound/RuntimeScoreHost.cpp`. Retain schedules and release tails, bound cumulative compiler storage and reclaim contexts off the performer. “Each activation pins one immutable definition generation until deinitialization. No address can be reused while leased.”
- [X] T044 [US3] Adopt all definitions, channels, media, curves and event destinations together for project and preview in `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp` and `native/blue-engine/src/engine/CsoundEngine.cpp`. Keep fixed-channel publication behind the same decision. Enable the private capability in `native/blue-engine/src/protocol/Capabilities.cpp` only after stock evidence.
- [X] T045 [US3] Integrate initial sound and private candidate staging, accepted revision reuse, fault status and lease cleanup in `packages/blue-app/src/main/shared-project-playback.ts` and `packages/blue-app/src/main/engine-bridge.ts`. Protect an already installed instrument from source typing on any rebuild.
- [X] T046 [US3] Run scenario 4 and private failure cases in `specs/134-shared-machine-playback/quickstart.md`. Record per-Track timing, phase, release, old peer and capacity evidence in `specs/134-shared-machine-playback/evidence.md`.

**Checkpoint** Both private modes work in shared Score and selected preview. Failed preparation cannot replace a valid program.

## Phase 6: User Story 4 — Live controls and Apply (P1)

**Goal** Make playback controls audible immediately and make instrument edits explicit. Covers FR-012–016.

**Independent test** Sustain a voice through a preset, source typing and Apply, then play another, undo, redo, break the code and recover. Check SC-004 and retained identities.

### Verification for User Story 4

- [X] T047 [P] [US4] Cover semantic labels, stable parameter and linked identities, dirty state, gesture cancel and commit → undo → redo for placement, mode, source, widget and preset in `packages/blue-app/src/shared/score-machine-history.test.ts` and `packages/blue-app/src/main/project-history-runtime-patches.test.ts`.
- [X] T048 [P] [US4] Cover a control with multiple occurrences, unrelated targets, automated precedence, failed batches and old release voices in `packages/blue-app/src/main/project-runtime-reconciliation.test.ts`. “Control identity requires the canonical Machine and stable parameter or widget ID. A preset batch is all-or-none.”
- [X] T049 [P] [US4] Test pending source isolation through seek, preview, failed Apply, delayed success after undo and new attacks with original tails in `packages/blue-app/src/main/shared-machine.integration.test.ts`.
- [X] T050 [P] [US4] Test Apply authority, flush, editor dismissal, recovery messages and attached/detached status in `packages/blue-app/src/renderer/tests/machine-editor.test.tsx` and `packages/blue-app/src/renderer/browser/project-performance.browser.test.tsx`.

### Implementation for User Story 4

- [X] T051 [US4] Create `packages/blue-app/src/main/shared-machine-reconciliation.ts` to own accepted source overlays, bindings by authored owner, dependency outcomes and audible history edges. Use `packages/blue-app/src/main/live-orchestra-reconciliation.ts` as a lifecycle reference. “Application state is pending, preparing, applied, failed or restart-required. Only an accepted generation may replace the audible version.”
- [X] T052 [US4] Extend `packages/blue-app/src/main/project-runtime-reconciliation.ts` and `packages/blue-app/src/main/project-history-runtime-patches.ts` to classify generation-only edits, live channel updates, preset batches and accepted edge restoration. Keep `packages/blue-app/src/shared/project-editor/patch-score-objects.ts` as the typed mutation path. Preserve automation, previous definitions and retryable failures.
- [X] T053 [US4] Wire Machine Apply and coalesced control decisions through `packages/blue-app/src/main/shared-project-playback.ts`, `packages/blue-app/src/main/main.ts` and `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp`. Update future attack bindings even on accepted schedules. Keep old voice contexts through deinitialization.
- [X] T054 [US4] Add accessible Apply to Audio and audible versus pending status to `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx`. Use existing host-document, semantic typography, confirmation and patch-flush conventions. Keep audition and Apply out of history.
- [X] T055 [US4] Run scenario 5 in `specs/134-shared-machine-playback/quickstart.md` with two linked placements and a detached window. Record accepted and authored revisions, dirty state, failure and recovery in `specs/134-shared-machine-playback/evidence.md`.

**Checkpoint** A draft cannot leak through a Score update. The performer can hear and identify each successful change.

## Phase 7: User Story 5 — Blue Live and Clips (P2)

**Goal** Use approved Machine resources from independent Live input and sequenced Clip playback. Covers FR-017–019 and FR-004.

**Independent test** Trigger all modes, Repeat and skip a busy tick. Launch a one-shot, loop and scene. Reject one scene member and audition while Live continues. Verify SC-006/007.

### Verification for User Story 5

- [X] T056 [P] [US5] Test valid private Live placements, malformed nested input, legacy Sound, linked replacements and atomic save/reload in `packages/blue-data/src/live/live-object.test.ts`, `packages/blue-app/src/shared/project-editor/machine-live-eligibility.test.ts` and `packages/blue-app/src/main/unified-library/project-adapter.test.ts`.
- [X] T057 [P] [US5] Verify trigger timing, fresh evaluation, skipped ticks, independent cancellation and old-peer rejection in `packages/blue-data/src/live/blue-live-trigger.test.ts`, `packages/blue-app/src/renderer/tests/blue-live-trigger-controller.test.ts` and `native/blue-engine/tests/cpp/test_project_input.cpp`.
- [X] T058 [P] [US5] Cover reservations, launch quantization, per-pass phase, launched mode, refresh rejection and scene atomicity in `packages/blue-data/src/clips/clip-playback.test.ts` and `packages/blue-app/src/main/clip-playback.test.ts`.
- [X] T059 [P] [US5] Create `packages/blue-app/src/main/shared-machine-performance.integration.test.ts` for Live and Clip overlap, accepted source overlays, all-mode routing, failure isolation, release and audition. “One Live batch belongs to one input owner and cancellation epoch. One Clip candidate belongs to one reservation, instance and cycle.”
- [X] T060 [P] [US5] Check mode changes, drag and drop, library insertion, trigger diagnostics and Clip status in `packages/blue-app/src/renderer/tests/blue-live-contract.test.ts`, `packages/blue-app/src/renderer/tests/blue-live-panels.test.tsx` and `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`.

### Implementation for User Story 5

- [X] T061 [US5] Prepare fresh Live Machine events and private bindings in `packages/blue-data/src/live/blue-live-trigger.ts` and `packages/blue-app/src/main/blue-live-trigger-controller.ts`. Use active execution policies, preserve cell order and keep single-flight Repeat timing.
- [X] T062 [US5] Admit grouped resources with managed voice tokens through `packages/blue-app/src/main/project-performance.ts` and `native/blue-engine/src/engine/ProjectPerformance.cpp`. Keep separate capacity, cancellation epochs, independent release and continuous input across preview.
- [X] T063 [US5] Broaden only valid Live placement acceptance in `packages/blue-data/src/live/live-sound-object-eligibility.ts` and `packages/blue-data/src/live/live-object.ts`. Keep malformed member diagnostics. Align `packages/blue-app/src/shared/project-editor/machine-live-eligibility.ts`, `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts`, `packages/blue-app/src/main/unified-library/project-adapter.ts` and `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx` with runtime-independent editing.
- [X] T064 [US5] Extend `packages/blue-data/src/clips/clip-playback.ts` and `packages/blue-app/src/main/clip-playback.ts` with Machine cycle qualification, accepted source and routing overlays, cached loop plans, all-or-none scene preparation and unchanged launch mode.
- [X] T065 [US5] Bind occurrence resets to successful crossings in `packages/blue-app/src/main/shared-project-playback.ts` and `native/blue-engine/src/engine/RuntimeScoreClips.cpp`. Release declined resources, honor stop/return and suppress pending refresh after preview takeover.
- [X] T066 [US5] Run scenario 6 from `specs/134-shared-machine-playback/quickstart.md` and record old and new placement compatibility, Live interruption checks and scene traces in `specs/134-shared-machine-playback/evidence.md`.

**Checkpoint** All modes have separate Live and Clip evidence. Unsupported runtime dependencies leave authored content intact.

## Phase 8: Polish and cross-cutting verification

- [X] T067 [P] Update `docs/manual/score.qmd`, `docs/manual/soundobjects.qmd`, `docs/manual/blue-live.qmd` and `docs/manual/clips.qmd` with takeover, lifetime, Apply, script permissions, older-build Live incompatibility and explicit fallback.
- [X] T068 [P] Verify current and historical disk, library and BlueShare composition, preserved inactive text, unsupported Java export and atomic failure in `packages/blue-app/src/main/unified-library/blueshare-import.test.ts`, `packages/blue-app/src/main/unified-library/export-compatibility.test.ts` and `packages/blue-data/src/sound-objects/machine-xml.test.ts`.
- [X] T069 [P] Add the three new sidecar suites to `.github/workflows/audio-clip-correctness.yml` with required sidecar flags, both supported Csound lines, platform paths and old-peer cases. Make missing fixtures or unexpected skips fail. Keep speed diagnostics opt-in.
- [X] T070 Review ownership, stale completions, external process cancellation, channel leases and cleanup against `docs/modularization.md`. Update its boundary map and audit public TSDoc and supporting types in `packages/blue-data/docs/supporting-types.ts`.
- [ ] T071 Run all commands and scenarios in `specs/134-shared-machine-playback/quickstart.md`, including type builds, tests, browser, native, manual, lint, typography, theme and whitespace checks. Record versions, outcomes and missing evidence in `specs/134-shared-machine-playback/evidence.md`.
- [ ] T072 Perform controlled desktop and device checks per `docs/desktop-audio-qualification.md` and `docs/performance-testing.md`. Retain raw output and report physical, timing and correctness results separately in `specs/134-shared-machine-playback/evidence.md`. Verify all seven outcomes and recheck licensing before handoff.

## Dependencies & Execution Order

### Phase dependencies

`Setup → Foundation → US1 → US2 → US3 → US4 → US5 → Polish`

- T001 precedes T002–T003. T004 defines mutual wire expectations. T005–T008 can proceed together. T009–T013 complete shared foundations before story implementation.
- US1 needs only those foundations and existing shared material. US2 integrates generated events with the US1 selection path. US3 builds on US2 occurrence provenance. US4 needs the US3 physical bindings. US5 uses both the accepted definition overlay and the US3 resource transaction.
- Each story starts with contract and regression cases. Confirm failures against the preceding checkpoint, implement the smallest passing change and run the independent test. Do not enable a capability on incomplete hosts. T067–T069 can proceed together after T066. T070–T072 close the feature.

### Parallel examples by story

| Story | Independent work after prerequisites |
| --- | --- |
| US1 | T014 selection geometry, T015 native scheduling, T016 host races, T017 browser state and T018 audio captures |
| US2 | T027 source semantics, T028 host execution, T029 integration and T030 serialized compatibility |
| US3 | T036 grouping, T037 stock staging, T038 codecs and T039 audio parity |
| US4 | T047 history, T048 control fan-out, T049 applied sound and T050 editor states |
| US5 | T056 placement, T057 managed input, T058 launch timing, T059 integration and T060 UI |

## Implementation Strategy

**MVP first**. Complete T001–T026. Demonstrate US1 on the existing engine with the new capability enabled, then test an older peer and confirm uninterrupted music on rejection. Keep Machine paths gated until their own checkpoints.

**Incremental delivery**. Use the same deterministic fixtures across the next four increments. Compare each accepted revision against the ordinary render and the preceding checkpoint. Run Live and Clip acceptance separately. Publish the compatibility guidance before releasing the broader Live placement behavior.

**Parallel team strategy**. Split verification by the table above. Integrate edits to the shared graph, scheduler and protocol in task order under one owner per file. Review the adoption and cancellation rules together before enabling a new path.

## Notes

Track runtime defects and missing evidence separately. A passing document checklist, an unavailable device or a skipped test cannot be counted as implementation acceptance.

## Phase 9: Convergence

- [X] T073 Rebind future private attacks on accepted schedules, including a sounding preview, at the successful Apply boundary while preserving held definitions, routes and occurrence clocks per FR-014 (partial)
- [X] T074 Publish compatible static control batches independently of unrelated failed Score generation, without accepting invalid edits, and test held audio per FR-013 (partial)
- [X] T075 Exercise one-shot and looping Clip launches and Return with all three Machine modes under the stock shared host per SC-006 (partial)

## Phase 10: Machine-owned tables

- [X] T076 Qualify and namespace fixed tables per surviving owner, including linked placements, widget substitutions and GEN01 metadata. Verify reuse and unchanged ordinary rendering.
- [X] T077 Lower private allocations and prove write ownership in the compiled voice. Test concurrent voices, rejection and reclamation on stock Csound 7.0 and 7.1.
- [X] T078 Bind Play, Power, cold and warm audition, Apply and linked performance paths to the startup inventory. Verify offset diagnostics and the file-backed granular Machine with captured output.
- [X] T079 Document the supported operations, recovery and remaining limitations in the contracts, manual and verification record.

## Phase 11: Machine feedback and live automation

- [X] T080 Display one recovery action using the timeline Machine name. Check docked and detached feedback and mixer subchannel selection.
- [X] T081 Follow the local playback clock in the interface and envelope editor. Record an automated gesture at its captured phase and verify undo and redo.
- [X] T082 Publish curve replacements and automation disablement to active voices. Verify capability negotiation, phase continuity and rejected changes with captured audio.
