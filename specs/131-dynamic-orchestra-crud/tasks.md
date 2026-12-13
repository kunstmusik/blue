# Tasks: Dynamic Orchestra CRUD

**Target** Blue 3.0.0 · **Branch** `codex/clip-launcher` · [Spec](spec.md) · [Plan](plan.md)

Use the [research](research.md), [data model](data-model.md), [editor contract](contracts/editors.md), [engine contract](contracts/engine.md) and [parity contract](contracts/parity.md). Paths are relative to the worktree root. Create the named files where absent. Run verification before and after the matching implementation. A [P] group can run concurrently once its preceding checkpoint is satisfied. Keep all boxes open until evidence exists.

## Implementation closeout

The four stories and their automated checks are implemented. The remaining
tasks cover release qualification. Use the [evidence and outstanding checks](quickstart.md#implementation-closeout)
to resume T061–T063, T080–T081 and T085 together. Record each desktop run once
and link it from the relevant tasks. Keep unqualified packaged profiles opt-in.

## Phase 1: Setup

- [X] T001 Review `AGENTS.md`, package guidance, [constitution](../../.specify/memory/constitution.md), `LICENSING.md`, package metadata, headers, notices and manual attribution. Record the original-code scopes, stock version, branch, baseline results and any existing failures in `specs/131-dynamic-orchestra-crud/quickstart.md`.
- [X] T002 [P] Build deterministic source, sparse ID, drum/lead, long release, overlapping fractional ID, mixer and Track project builders in `packages/blue-data/src/blue-data/live-orchestra-fixtures.ts` for tests only. Pin exact note positions and audible discriminators.
- [X] T003 [P] Add a disposable stock host probe in `native/blue-engine/tests/cpp/test_orchestra_order.cpp` and register in `native/blue-engine/tests/cpp/CMakeLists.txt`. Reproduce public early replacement, late named writer after mixer and uncorrected private p1. Include reserved-source and no-edit controls.
- [X] T004 [P] Reproduce conflicting ID plus Use changes corrupting channel association in `packages/blue-app/src/shared/project-editor/orchestra-assignment.test.ts`. Pin original ID, selection, channel, history, order and references on rejection. Keep the regression for T017.

## Phase 2: Foundational prerequisites

- [X] T005 Compare Java Arrangement and InstrumentAssignment at the research revision and current Blue CSD, project, standalone, Library and BlueShare behavior in `packages/blue-data/src/instruments/live-orchestra-compatibility.test.ts`. Pin absent enabled default, disabled bodies, significant whitespace, unknown/invalid diagnostics, retained unsupported instruments, atomic failure and unchanged canonical XML, disk and library copies.
- [X] T006 [P] Specify projection tests using T002 in `packages/blue-data/src/blue-data/live-orchestra-plan.test.ts` for startup parity, eligible leaf grammar, unaccounted dependencies, sparse and dense ordering, address collisions, inactive slots and renamed-strip Master fallback.
- [X] T007 [P] Freeze the byte layout, tags, negotiated ceilings and success/failure vectors for commands 0x50–0x54 in `specs/131-dynamic-orchestra-crud/contracts/engine.md` and `native/blue-engine/tests/fixtures/orchestra-revisions/v1.json`. Include stale owner, bad UTF-8, sizes, duplicate owners and unknown versions.
- [X] T008 [P] Exercise document keys, assignment copies and history restoration through `packages/blue-app/src/main/live-orchestra-identities.test.ts`. “A duplicate or recreated owner always gets a fresh key.” Verify renumber, stable replacement, ID reuse and group/Track incarnation.
- [X] T009 [P] Add TypeScript conformance and old-sidecar negotiation tests using T007 in `packages/blue-engine-client/tests/orchestra-revision-protocol.test.ts`. “A token may repeat only with identical bytes in its generation.”
- [X] T010 [P] Add native codec and bounded lifecycle cases using T007 in `native/blue-engine/tests/cpp/test_orchestra_revision.cpp`. Exercise invalid sizes, stale bases, malformed operations, lost results, retransmit, cancellation and overflow. Register in `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T011 [P] Define the editor read, subscribe, Apply and status contract with runtime payload and sender checks in `packages/blue-app/src/shared/live-orchestra.ts` and `packages/blue-app/src/shared/live-orchestra.test.ts`. Cover stale sequence, detached binding, null sounding state, labels and refusal reasons.
- [X] T012 [P] Implement and export bounded v1 codecs and client methods in `packages/blue-engine-client/src/orchestra-revision-protocol.ts`, `packages/blue-engine-client/src/protocol.ts`, `packages/blue-engine-client/src/capabilities.ts`, `packages/blue-engine-client/src/engine-client.ts` and `packages/blue-engine-client/src/index.ts`. Pass T009, keeping negotiation optional for ordinary playback.
- [X] T013 [P] Implement matching native codec and command registry in `native/blue-engine/src/protocol/OrchestraRevisionProtocol.h`, `native/blue-engine/src/protocol/OrchestraRevisionProtocol.cpp`, `native/blue-engine/src/protocol/Protocol.h` and `native/blue-engine/CMakeLists.txt`. Pass T010 parsing cases. Leave feature advertisement disabled until readiness is established.
- [X] T014 [P] Implement immutable owner/definition and dependency descriptions in `packages/blue-data/src/blue-data/live-orchestra-plan.ts`. “One version denotes one immutable body and binding set.” Enforce the positive source grammar and exact fixed-program comparison. Expose only needed documented types through `packages/blue-data/src/index.ts`.
- [X] T015 [P] Preserve assignment history node identity across detached snapshots and restores in `packages/blue-app/src/shared/project-editor/identity.ts`, `packages/blue-app/src/shared/project-editor/history-node-identity.ts` and `packages/blue-app/src/main/project-history-graph.ts`. Verify T008 and avoid any serialization change.
- [X] T016 Generate and validate an optional ordered numeric layout in `packages/blue-data/src/arrangement.ts`, `packages/blue-data/src/blue-data/csd-policy.ts` and `packages/blue-data/src/blue-data/csd-parameter-score.ts`. Pin source, Track, control, automation, reader and mixer positions before filtering disabled rows. Keep normal disk output stable and expose the layout to the scheduled host.
- [X] T017 Prevalidate duplicate and blank ID changes atomically in `packages/blue-data/src/arrangement.ts` and `packages/blue-app/src/shared/project-editor/patch-document.ts`. Prevent partial mixer and Use updates and pass T004 with rejected commit and history assertions.
- [X] T018 Run the T003 proof against T016 for both mixer modes and cold/warm sessions. Record results, failed controls, ordering limits, compiler lock observations and slot reuse strategy in `specs/131-dynamic-orchestra-crud/research.md`. Require at least one positive overlapping case before connecting the live path.

**Checkpoint.** Codec, owner, qualification and stock order proofs exist. Failure to prove private ordering is a design blocker for that layout. Keep ordinary playback usable.

## Phase 3: User Story 1 — Revise an instrument while listening (P1, MVP)

**Goal.** Explicitly apply a Generic body during scheduled Score or Clips playback. Retain previous voices and sources. Covers FR-001–003, FR-005–006 and FR-008–012.

**Independent test.** Use the US1 row in [quickstart](quickstart.md). Hold A across Apply C. Earlier and later notes, drums and delay must null against one performed reference. Type and save a broken draft and exercise Undo and Redo.

### Verification

- [X] T019 [P] [US1] Add preparation, claim and release races to `native/blue-engine/tests/cpp/test_orchestra_revision.cpp` and `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp`. Cover same p1, independent releases, stale handles, block rounding, repeated edits, suppression, genuine host faults and invalidation at Stop.
- [X] T020 [P] [US1] Add editor and preload tests in `packages/blue-app/src/preload/live-orchestra.test.ts` and `packages/blue-app/src/renderer/browser/live-orchestra.browser.test.tsx`. Verify IME settlement, flush rejection, focused shortcut, double Apply, Save, popout, keyboard and unchanged Blue Live and Library behavior.
- [X] T021 [P] [US1] In `packages/blue-app/src/main/live-orchestra-history.test.ts` exercise A → draft B → Apply C → draft D, intervening edits, commit → undo → redo, grouping, save checkpoints, evictions, failed apply, Cancel, pending Undo and late result after replacement.
- [X] T022 [P] [US1] Build independent oracle cases in `packages/blue-data/src/blue-data/shared-playback-reference.test.ts` and the stock integration harness in `packages/blue-app/src/main/live-orchestra-parity.integration.test.ts`. Cover both modes, eligible Score, Clips and mixed playback, field visibility, overlapping release tails, unchanged startup and wrong-time/identity controls.

### Implementation

- [X] T023 [P] [US1] Implement a bounded state machine in `native/blue-engine/src/engine/OrchestraRevisionPublication.h` and `native/blue-engine/src/engine/OrchestraRevisionPublication.cpp` with predecessor guards, atomic block claim, cancellation, inspect/retry and receipt drain. “Frame zero is valid. Applied revisions increase independently of document revisions.”
- [X] T024 [P] [US1] Prepare private bodies and track slot, program and byte budgets in `native/blue-engine/src/csound/StockOrchestraRevision.cpp` and `native/blue-engine/src/csound/StockOrchestraRevision.h`. Serialize compiler access with `native/blue-engine/src/csound/StockColdMixer.cpp`. Validate the bounded body and collisions natively. Quarantine failed or cancelled compiles. “Reuse only after the final activation and all dependent references retire.”
- [X] T025 [P] [US1] Extend `packages/blue-data/src/blue-data/shared-playback-reference.ts` and create `packages/blue-data/src/blue-data/csd-performed-orchestra.ts` to reconstruct applied logical definitions per onset in one independent stock CSD. Include warm prefix, exact fields, ordered releases and mixer tails. Preserve fixed-dependency rejection for other differences.
- [X] T026 [P] [US1] Carry entry, affected owner and state IDs on typed, structural, rollback and replay transitions from `packages/blue-app/src/main/project-history.ts` to `packages/blue-app/src/main/project-runtime-reconciliation.ts`. Implement `packages/blue-app/src/main/live-orchestra-reconciliation.ts` including memory accounting and pruning. “Only confirmed changes create audible history edges.”
- [X] T027 [US1] Bind scheduled attacks to versioned private addresses in `native/blue-engine/src/csound/RuntimeScoreHost.cpp` and `native/blue-engine/src/engine/RuntimeScoreReconciliation.cpp`. Preserve actual dispatch identity and authored p-fields during init, performance and final release, and fence reuse through deinit. Keep tie eligibility unchanged.
- [X] T028 [US1] Adopt the map with affected schedule and mixer bindings in `native/blue-engine/src/engine/RuntimeScoreSession.cpp` and `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp` before new onsets. Record successful frame/order through `native/blue-engine/src/engine/SharedPlaybackCapture.h`. Check conflicting revisions, pause, parked hosts and generation teardown.
- [X] T029 [US1] Wire native workers, stop/join, command handling and per-session feature checks in `native/blue-engine/src/engine/CsoundEngine.cpp`, `native/blue-engine/src/ipc/ZmqHandler.cpp`, `native/blue-engine/src/protocol/Capabilities.cpp` and `native/blue-engine/CMakeLists.txt`. Enable the candidate for testing via `BLUE_TEST_LIVE_ORCHESTRA=1` without bypassing any readiness checks. Preserve compile guards and gate receipts. Exercise T019 and T010 with older peers and delayed workers.
- [X] T030 [US1] Add bridge operations and recoverable outcomes in `packages/blue-app/src/main/engine-bridge.ts` and `packages/blue-app/src/main/live-orchestra-reconciliation.ts`. Fence commit and preparation separately, inspect lost replies, and clean up on Stop, Audio Off, Save As, supersession and failure.
- [X] T031 [US1] Feed accepted detached definitions into `packages/blue-app/src/main/shared-project-playback.ts`, `packages/blue-app/src/main/clip-playback.ts`, `packages/blue-app/src/main/live-mixer-project.ts` and `packages/blue-app/src/main/main.ts`. Keep authored fresh startup and Disk renders. Prove unrelated Score edits, checks, rebinds and launches remain usable during invalid drafts.
- [X] T032 [US1] Register validated main endpoints and typed read/subscribe/Apply in `packages/blue-app/src/main/ipc/playback-runtime-ipc.ts`, `packages/blue-app/src/main/ipc/main-process-ipc-inventory.test.ts`, `packages/blue-app/src/preload/preload.ts` and `packages/blue-app/src/renderer/types/global.d.ts`. Limit each sender to its active project or authorized Track and dispose listeners.
- [X] T033 [US1] Connect project-only Apply, version status and Output details in `packages/blue-app/src/renderer/components/workbench/panels/OrchestraPanel.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/orchestra/InstrumentEditorPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/orchestra/GenericInstrumentEditor.tsx`. Settle composition, end grouping, flush patches, then submit by button or Cmd/Ctrl+Shift+Enter.
- [X] T034 [US1] Run T019–T022 and extend `packages/blue-app/src/main/live-orchestra-parity.integration.test.ts` through the actual app and staged engine. Verify all US1 controls, unchanged mixer gates and repeated valid edits after failed source. Record MVP evidence in `specs/131-dynamic-orchestra-crud/quickstart.md`.

**Checkpoint.** US1 can be demonstrated on its own before any cold add or retirement UI.

## Phase 4: User Story 2 — Add a sound to a running arrangement (P2)

**Goal.** Introduce an instrument absent at startup and hear it on a later note. Covers FR-003–005, FR-008–012.

**Independent test.** Start the drums-only fixture, add a bass, play it and an independent copy, exhaust a reserved position and correct a failed preparation without interrupting drums.

### Verification

- [X] T035 [P] [US2] Test allocation, default Master routing, disabled assignments, identical body copies, no eligible address, renamed strips and source summation order in `packages/blue-data/src/blue-data/live-orchestra-plan.test.ts`.
- [X] T036 [P] [US2] Test complete and cancelled imports from files and Libraries, empty Add, paste, enable, duplicate, replace and rollback in `packages/blue-app/src/main/live-orchestra-history.test.ts`. Cover Windows and Unicode paths, exact independent copies, draft duplication, dirty state, Undo and Redo.
- [X] T037 [P] [US2] Test previously absent definitions, mixed source/effect compile contention, stale tokens, budgets, teardown and reusable slot exhaustion in `native/blue-engine/tests/cpp/test_orchestra_revision.cpp`.

### Implementation

- [X] T038 [US2] Reserve silent source sites and stable bus/strip bindings in `packages/blue-data/src/blue-data/csd-mixer-codegen.ts`, `packages/blue-data/src/blue-data/csd-parameter-score.ts` and `packages/blue-data/src/mixer/live-mixer-plan.ts`. Preserve exact inactive output, rendered ordering, gates, meters and Master fallback.
- [X] T039 [US2] Activate complete cold targets and default routes together in `native/blue-engine/src/csound/StockOrchestraRevision.cpp`, `native/blue-engine/src/csound/LiveMixerHost.cpp` and `native/blue-engine/src/engine/OrchestraRevisionPublication.cpp`. “Each enabled address resolves to exactly one eligible owner.” Reject exhaustion or unrepresentable ordering without consumption of the old map.
- [X] T040 [US2] Reconcile a single accepted operation from Add, duplicate, import, paste, enable and replacement in `packages/blue-app/src/main/live-orchestra-reconciliation.ts` and `packages/blue-app/src/shared/project-editor/snapshot-mixer-orchestra.ts`. Keep semantic labels, blank-row status, independent editor keys and automatic preparation for complete definitions.
- [X] T041 [US2] Prove first future attack through cold and direct routes in `packages/blue-app/src/main/live-orchestra-parity.integration.test.ts` and `packages/blue-app/src/renderer/browser/live-orchestra.browser.test.tsx`. Include independent edits and history restoration. Verify that missed attacks are never replayed.

**Checkpoint.** At least one genuine post-start introduction succeeds with each mixer mode.

## Phase 5: User Story 3 — Disable, remove and renumber safely (P2)

**Goal.** Safely change future targeting while existing releases continue. Covers FR-003–012.

**Independent test.** Use two existing assignments, queue a multi-Track scene, disable and renumber one, then remove and reuse its address. Release the old notes independently and undo the actions.

### Verification

- [X] T042 [P] [US3] Extend `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp` with retired targets, same-address reuse, queued scene refusal, unrelated pending actions, Return and loop-boundary starts. Check original releases and stale handles.
- [X] T043 [P] [US3] Add renumber, duplicate and blank rollback, combined Use/ID edits, Cut, disable, remove, selection and history assertions in `packages/blue-app/src/renderer/tests/orchestra-arrangement-actions.test.tsx` and `packages/blue-app/src/main/live-orchestra-history.test.ts`.
- [X] T044 [P] [US3] Cover full release, renumber without score-text edits, original p1 tags, stale owners and old mixer routes in `packages/blue-data/src/blue-data/shared-playback-reference.test.ts`.

### Implementation

- [X] T045 [US3] Preserve old route leases and implement withdrawal, ID change, re-enable and whole-group revalidation in `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp` and `native/blue-engine/src/engine/OrchestraRevisionPublication.cpp`. Do not redirect existing scheduled work to a newly reused number.
- [X] T046 [US3] Reconcile structural targets, surviving control references and relevant pending launches in `packages/blue-app/src/main/live-orchestra-reconciliation.ts` and `packages/blue-app/src/main/shared-project-playback.ts`. Keep ambiguity diagnostics through unrelated edits and reconcile accepted endpoints on Undo.
- [X] T047 [US3] Implement **Renumber Instrument** in `packages/blue-app/src/shared/project-editor/snapshot-mixer-orchestra.ts`. Preserve selection by owner, restore invalid text and display diagnostics in `packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/orchestra/arrangement-table/arrangement-columns.tsx`.
- [X] T048 [US3] Verify stale editor, sparse layout refusal, post-delete releases, failed queued scene and Undo after retirement using `packages/blue-app/src/main/live-orchestra-parity.integration.test.ts`. Require a wrong-release negative control and no orphaned control writes.

**Checkpoint.** Reusing an ID never transfers a prior activation or pending operation.

## Phase 6: User Story 4 — Change a Track's own instrument (P3)

**Goal.** Retarget only assignable attacks, including ongoing Clip cycles, and safely clear embedded instruments. Covers FR-001–012 for Tracks.

**Independent test.** In a detached editor change a Track instrument while a one-shot and loop are in progress on separate Tracks. Check next attack, explicit note, recorded audio, Return, original target and missing-target refusal.

### Verification

- [X] T049 [P] [US4] Test pre-override provenance, fractional IDs, assignable and preserved events, independent readers and changes mid-cycle in `packages/blue-data/src/score/runtime-score.test.ts` and `packages/blue-data/src/clips/live-orchestra.test.ts`.
- [X] T050 [P] [US4] Cover Track create, replace, clear, library drop, history, pending Apply, Track recreation and detached sender rejection in `packages/blue-app/src/main/live-orchestra-history.test.ts` and `packages/blue-app/src/renderer/tests/track-instrument-editor-window.test.tsx`.
- [X] T051 [P] [US4] Add coincident Track replacement with queued launch, one-shot, loop wrap, Score join, Stop and Return in `native/blue-engine/tests/cpp/test_runtime_score_reconciliation.cpp`. Check no doubled attack or unrelated source change.

### Implementation

- [X] T052 [US4] Preserve event metadata in `packages/blue-data/src/score/score-generation-options.ts`, `packages/blue-data/src/score/track/track.ts`, `packages/blue-data/src/score/runtime-score-provenance.ts` and `packages/blue-data/src/score/score.ts`. “Keep original p1 and explicit versus assignable targeting.” Pin generated Track and helper identities.
- [X] T053 [US4] Carry this metadata through `packages/blue-data/src/score/runtime-score.ts`, `packages/blue-data/src/clips/clip-playback.ts`, `packages/blue-app/src/main/runtime-score-candidate.ts` and `packages/blue-engine-client/src/orchestra-revision-protocol.ts`. Validate original targets for clear and bind current and next cycles separately.
- [X] T054 [US4] Resolve Track overlay at onset in `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp` and `native/blue-engine/src/csound/RuntimeScoreHost.cpp`. Switch dependent targets at the edit boundary without replacing Clip contents. Retain prior state if clear cannot resolve the underlying target.
- [X] T055 [US4] Connect Track structural events, apply, current owner and status in `packages/blue-app/src/main/live-orchestra-reconciliation.ts`, `packages/blue-app/src/main/track-editor-runtime-status.ts` and `packages/blue-app/src/shared/track-instrument-editor-contract.ts`. Preserve BSB and BlueX7 activity flags.
- [X] T056 [US4] Wire `packages/blue-app/src/renderer/components/workbench/panels/score/TrackInstrumentControl.tsx` and `packages/blue-app/src/renderer/components/track-instrument-editor/TrackInstrumentEditorPage.tsx` through the common editor contract. Await detached patch drain, validate ownership and discard stale updates on navigation or closure.
- [X] T057 [US4] Extend `packages/blue-data/src/blue-data/csd-performed-orchestra.ts` and `packages/blue-app/src/main/live-orchestra-parity.integration.test.ts` for assignable and fixed targets in mixed playback. Run T049–T051 including both lifetimes, valid/invalid fallback and exact Return timing.

**Checkpoint.** Track and Orchestra owners can be changed independently of each other.

## Phase 7: Polish and cross-cutting concerns

- [X] T058 [P] Add mandatory shipping-path comparisons to `.github/workflows/audio-clip-correctness.yml` and exercise legacy negotiation in `packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts`. Keep all rates, 100 edits, failure cases, negative controls and parity assertions in ordinary CI, with no speed assertions.
- [X] T059 [P] Add opt-in packaged edit workload, device trace checks and registration in `packages/blue-app/src/main/live-orchestra.performance.test.ts`, `scripts/run-performance-tests.mjs`, `scripts/run-performance-tests.test.mjs` and `docs/performance-testing.md`. Verify the evidence validator with missing frames, late callbacks, wrong version and nonconsecutive document revisions.
- [X] T060 [P] Update `docs/manual/orchestra.qmd`, `docs/manual/clips.qmd`, `docs/manual/mixer.qmd`, `docs/blue-engine.md` and `native/blue-engine/README.md` with actual commands, explicit Apply, history, unsupported cases, startup and release behavior. Preserve manual terms and correct outdated packaged mixer wording.
- [ ] T061 Verify `packages/blue-app/src/renderer/browser/live-orchestra.browser.test.tsx` on supported desktops. Inspect normal-size main, detached and Track windows, focus, IME, shortcuts, accessible status, progress, failure recovery and Library isolation. Record the results in `specs/131-dynamic-orchestra-crud/quickstart.md`.
- [ ] T062 Execute the [parity and device protocol](contracts/parity.md) with matched packaged builds and unchanged scheduling defaults. Record per-profile raw evidence, hashes, preparation, CPU, callback, continuity, null and failure verdicts in `specs/131-dynamic-orchestra-crud/quickstart.md`. Missing hardware remains open.
- [ ] T063 Gate supported profiles in `native/blue-engine/src/protocol/Capabilities.cpp` and `packages/blue-app/src/main/engine-bridge.ts` on demonstrated capability and readiness. Rerun current and old peer tests, package builds, docs, type checks, lint, workspace, native and whitespace commands in `specs/131-dynamic-orchestra-crud/quickstart.md`. Link proof for each success criterion from `specs/131-dynamic-orchestra-crud/spec.md` before closing.

## Dependencies & Execution Order

- T001 → T002–T004 → T005–T018 → US1. Within foundations, T009/T010 consume T007, T012 follows T009, T013 follows T010, T014 follows T006 and T015 follows T008. T016–T018 integrate and gate the result. Keep the T004 reproduction local with its fix until green.
- US1 → US2 and US3 → US4 → qualification. US3 can be demonstrated with pre-existing assignments. Run US2 before US3 integration because both edit publication and reconciliation. US4 can develop its targeting tests against existing Tracks after T034. Coordinate shared test files.
- Within a story, run the verification tasks first. Then implement in order except independent [P] groups. Run the story's tests again before proceeding. T058–T060 can run together. T063 requires T061 and T062.
- SC-001 uses T019, T034, T041, T048, T057 and T058. SC-002 uses T022, T025 and the story parity cases. SC-003 uses T004, T008, T020–T021, T036, T043, T050 and T061. SC-004 uses T059 and T062.

## Parallel examples

| Story | Concurrent work after its prerequisite |
| --- | --- |
| US1 | T019 native races, T020 browser and preload, T021 history, T022 rendering. Then T023–T026 own separate modules. |
| US2 | T035 data admission, T036 imports and T037 native limits. |
| US3 | T042 pending sources, T043 editor/history and T044 reference rendering. |
| US4 | T049 data provenance, T050 detached editor/history and T051 native crossings. |

## Implementation Strategy

Demonstrate US1 through T034 first. Use capability negotiation in development and retain the opt-in switch for packaged trials. Add cold definitions, retirement and Track overrides one complete story at a time. Require a passing positive example for every promised operation. An unsupported diagnosis alone never completes a required workflow. Capture, MIDI recording and instrument graph expansion stay outside this task list.

## Phase 8: Convergence

- [X] T064 CRITICAL Keep accepted before/after sounds available for every undoable source edit. Coordinate pruning in `project-history.ts` and `live-orchestra-reconciliation.ts` within the existing memory limit. In `live-orchestra-history.test.ts`, force near-limit retention and verify Apply → Undo → Redo restores text, dirty state and sound together per Constitution III, FR-008, T026 (contradicts)
- [X] T065 CRITICAL Preserve the obligation to undo an already claimed change independently of its redo entry in `live-orchestra-reconciliation.ts`. Delay the receipt for B after A → Apply B → Undo → draft C in `live-orchestra-history.test.ts` and verify A sounds, C stays a draft and later explicit intents still win per Constitution III, FR-008, US1/AC4, T021, T026 (contradicts)
- [X] T066 CRITICAL Label ID changes **Renumber Instrument** in `snapshot-mixer-orchestra.ts`. Drive the actual Arrangement field through `project-store.ts` in T043 and T047, verifying rejected blank or duplicate input restores the previous ID with feedback, selection follows the owner and Undo/Redo preserves Use, mixer association and score text per Constitution III, US3/AC2, T043, T047 (contradicts)
- [X] T067 Close the shared table write gap in `LiveOrchestraScope.h` and the generated data checks. Exercise `copya2ftab` and equivalent writes against a table read by a held voice. Require safe refusal when isolation is unproven, unchanged output and positive local array and filter cases in both admission paths per FR-006, FR-010, FR-011, T014, T024 (contradicts)
- [X] T068 Exercise a compilable revision that fails only on a later note’s initialization in the staged engine. Distinguish revision failures from genuine host faults in `StockOrchestraRevision.cpp` and `RuntimeScoreReconciliation.cpp`. Refuse unsafe changes or restore the prior definition with diagnostics, preserving unrelated voices, tails and transport. Verify correction and retry per FR-010, US1/AC3, T019, T024, T034 (partial)
- [X] T069 Bind Apply to the exact body settled by this gesture in `use-live-orchestra-apply.tsx` and the typed main Apply contract. Race a second window’s commit between flush and status refresh, refuse the stale gesture and verify the final character is included on retry per FR-002, FR-010, US1/AC2, US1/AC4, T032–T033 (partial)
- [X] T070 Use the accepted mixer bindings for independent Score preparations in `shared-project-playback.ts`. Extend `live-orchestra-workflow.integration.test.ts` through pending subchannel, effect and Send changes followed by a note edit, reader extension, Apply and queued Return. Verify original timing and routes and continue rejecting edits that actually depend on pending routing per FR-005, FR-009, T031 (partial)
- [X] T071 Expose current, edited, preparing and failed states and authored versus accepted versions through the refresh tooltip and accessible description in `use-live-orchestra-apply.tsx`. Distinguish a playing fixed definition from audio off in `shared-project-playback.ts`. Test both without a persistent status row or duplicate toast per FR-001, US1/AC1, T033 (partial)
- [X] T072 Fence late Apply completions across Save As even within one directory in `main.ts` and `shared-project-playback.ts`. Test delayed preparation and publication through the production lifecycle for same-directory and moved saves, pause, Stop, Audio Off, device loss and project replacement. Check accepted sound and absence of stale success per FR-010, edge cases, T030 (partial)
- [X] T073 Complete T035 and T037–T039 with an ordered silent source and an independently reserved default route for an owner absent at startup. Publish both atomically through `StockOrchestraRevision.cpp` and `OrchestraRevisionPublication.cpp`. In T041 prove the first future Score and Clip notes with mixing on and off, no replay, and unchanged audio on contention or exhaustion per US2/AC2, FR-004–005, T035, T037–T039, T041 (missing)
- [X] T074 Reconcile complete Add, import, duplicate, paste, enable and replacement gestures automatically in `live-orchestra-reconciliation.ts` through T036 and T040. Keep blank rows and dependent drafts pending. Replace mocked new-owner evidence with a real T041 workflow proving independent copies, Windows and Unicode import rollback, live refusal recovery and audible Undo/Redo per US2/AC1–3, FR-003, FR-008, T036, T040–T041 (missing)
- [X] T075 Complete T042 and T044–T046 with owner-based withdrawal, renumber, re-enable and reuse across main, the revision protocol and `RuntimeScoreSharedSession.cpp`. Retain original voice and route leases, revalidate future notes and whole queued groups and preserve unrelated actions. Prove via T048 that identical addresses cannot redirect old releases or controls, including across Undo, with an independent render and a wrong-release control per US3/AC1–3, FR-006–008, FR-011, T042, T044–T046, T048 (missing)
- [X] T076 Retain original fractional p1 and assignability through `score-generation-options.ts`, Score, Clips and native dispatch in T049 and T051–T054. Resolve embedded overrides at onset, diagnose unresolved Clear and preserve explicit targets and audio readers. Extend `csd-performed-orchestra.ts` and T057 to compare coincident one-shot, wrap, launch and Return in both modes per US4/AC1–3, FR-004–007, FR-011, T049, T051–T054, T057 (missing)
- [X] T077 Connect main and detached Track editor ownership, status, structural history and Apply in T050 and T055–T056. Bind real IPC reads, updates and requests to the authorized Track incarnation in `main.ts`. Test patch drain, library drop, replace, clear, Undo/Redo, existing activity flags, window closure and Track recreation per US4/AC1–3, FR-001–003, FR-008, T032, T050, T055–T056 (missing)
- [X] T078 Make a self-contained four-second SoundObject loop fixture in `live-orchestra-workflow.integration.test.ts` at 44.1 kHz and ksmps 16 with a functional Generic voice beside an unchanged BlueSynthBuilder. Compare samples through multiple wraps and Apply in both modes, including first-block inserts and tails, without requiring a local project per US1 additional playback coverage, SC-002, T034 (partial)
- [X] T079 Require staged Orchestra comparisons in `.github/workflows/audio-clip-correctness.yml` through T058. Extend the parked stress test to 100 edits and reversals during sounding Score, Clips and mixed runs at both rates and lifetimes with both mixer paths. Require exact full-tail independent renders, wrong-time and wrong-identity controls, failure recovery and older-peer fallback in ordinary CI without timing thresholds per SC-001–002, FR-012, T022, T034, T058 (partial)
- [ ] T080 Use the completed T059 [device workload](../../docs/performance-testing.md#measure-edits-to-a-running-orchestra) and its trace validator to collect T062 matched packaged trials on all three platforms at both rates and buffer sizes with two sources, 48 effects, held release and repeating Clip. Separate cold starts and warmup from eight measured passes and retain raw deadline, continuity, CPU and audio evidence per SC-004, T059, T062 (physical evidence outstanding)
- [ ] T081 Complete T061–T063 with keyboard, focus, IME, detached-window and history checks for all four workflows in both modes on supported desktops. Record results and verification links in the Spec 131 quickstart and success criteria. Retain opt-in for unproven packaged profiles and verify capability and readiness gates, legacy fallback, package builds and workspace checks before enabling qualified profiles per SC-003–004, FR-012, plan qualification, T061–T063 (partial)
- [X] T082 Align the operation table in `docs/blue-engine.md` with the implemented Apply path and complete T060 across the Orchestra, Clips and Mixer manuals and `native/blue-engine/README.md`. Distinguish supported and fixed definitions, history, held releases, startup and packaged availability. Verify examples against the qualified feature set and build the documentation per FR-001, FR-009, FR-012, T060 (partial)

## Phase 9: Convergence

- [X] T083 Compare every attack and release in the 100-edit playback matrix against its confirmed instrument change in `live-orchestra-workflow.integration.test.ts`. Require a control that detects a wrong definition or missing note per SC-001, FR-005–006, T079 (partial)
- [X] T084 Import a complete Generic Instrument from a Unicode path into the staged engine, edit an independent copy and verify audible Undo and Redo with the original intact in `live-orchestra-workflow.integration.test.ts` per US2/AC1–3, FR-004, FR-008, T074 (partial)
- [ ] T085 Record keyboard and IME evidence and controlled physical callback, continuity, CPU, preparation and render evidence from the macOS, Windows and Linux packaged builds in `quickstart.md` before enabling those profiles per SC-003–004, T061–063, T080–081 (partial)
