# Tasks: Shared Project Audio for Blue Live and Piano Roll audition

**Prerequisites** [Spec](spec.md), [plan](plan.md), [research](research.md), [model](data-model.md), [desktop](contracts/desktop.md), [engine](contracts/engine.md), [verification](contracts/verification.md) and [quickstart](quickstart.md).

## Format and path conventions

Paths are repository-relative. Create named new modules or suites when absent. Each [P] group can proceed independently after its prerequisites. Add the verification first and reproduce existing gaps where possible. Use the existing Vite+ imports and separate functional work from timing assertions.

## Phase 1: Setup

- [X] T001 Check licensing, component notices, file headers and package guidance under `LICENSING.md`, `packages/blue-app/AGENTS.md` and `packages/blue-data/AGENTS.md`. Record original-code-only scope, Java revision and baseline test commands in `specs/133-share-bluelive-audio/research.md`.
- [X] T002 [P] Build original synthetic zero-Track, shared, stock-only and tuned-roll projects with enabled and invalid sets, p1/p3-sensitive sources and a stateful return in `packages/blue-app/src/test-support/project-performance.ts`. Record expected note order and authored settings independently.
- [X] T003 [P] Lock Java LiveData and PianoRoll preservation, historical flags, sparse sets, shared references, malformed input, standalone copy and safe save in `packages/blue-data/src/live-data.test.ts` and `packages/blue-data/src/live/live-object-set-preservation.test.ts`.
- [X] T004 [P] Add isolated native probes for parked stock time, named and string fields, exact release, callback diagnostics, compiler binding refresh and child failure on stock 7.0 and 7.1 in `native/blue-engine/tests/cpp/test_project_performance_probe.cpp` and register in `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T005 Record probe observations, supported host combinations, affected pointers and public API limits in `specs/133-share-bluelive-audio/contracts/engine.md`. Confirm unchanged cold Play and disk baselines using `packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts` before implementation.

## Phase 2: Foundational prerequisites

- [X] T006 [P] Add cross-peer byte vectors, capability absence, malformed lengths, stale generations, duplicate requests and failure outcomes in `packages/blue-engine-client/tests/project-performance-protocol.test.ts`.
- [X] T007 [P] Mirror success, original text bytes, overflow, stale identity and cancellation vectors in `native/blue-engine/tests/cpp/test_project_performance_protocol.cpp` and register in `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T008 [P] Test overlapping starts, explicit holds, retiring devices, cancellation, late results, mode changes and cold drain in `packages/blue-app/src/main/project-audio-coordinator.test.ts`.
- [X] T009 [P] Test forged windows, stale begins, late ends, unsupported peers, publication order and teardown in `packages/blue-app/src/main/project-performance.test.ts`.
- [X] T010 [P] Allocate matching feature names, command IDs, payloads and receipts in `packages/blue-engine-client/src/capabilities.ts`, `packages/blue-engine-client/src/protocol.ts`, `packages/blue-engine-client/src/project-performance-protocol.ts`, `packages/blue-engine-client/src/engine-client.ts` and `packages/blue-engine-client/src/index.ts`. Preserve old protocol behavior.
- [X] T011 [P] Implement the agreed envelopes and validated decoding in `native/blue-engine/src/protocol/Protocol.h`, `native/blue-engine/src/protocol/ProjectPerformanceProtocol.h` and `native/blue-engine/src/protocol/ProjectPerformanceProtocol.cpp`. Register build inputs in `native/blue-engine/CMakeLists.txt`. Advertise each capability only when functional.
- [X] T012 [P] Add explicit hold, active-use accounting, automatic cold drain, failure recovery and a retirement barrier in `packages/blue-app/src/main/project-audio-coordinator.ts`. Enforce “One realtime device owner per project generation.”
- [X] T013 [P] Define typed performance requests, outcomes, applied targets, availability and arm state in `packages/blue-app/src/shared/project-performance.ts`, `packages/blue-app/src/shared/runtime-score-playback.ts` and `packages/blue-app/src/shared/blue-live-status.ts`. Keep snapshots serializable.
- [X] T014 Expose the typed methods via `packages/blue-app/src/preload/preload.ts` and `packages/blue-app/src/renderer/types/global.d.ts`. Validate inputs and sender ownership in `packages/blue-app/src/main/ipc/project-performance.ts`. Enforce “Derive owner from sender and session.”
- [X] T015 Bind `packages/blue-app/src/main/project-performance.ts` to the captured session in `packages/blue-app/src/main/engine-bridge.ts` and `packages/blue-app/src/main/shared-project-playback.ts`. Reject stale admission, route disconnects and settle all uses before disposal. Keep whole-object audition exclusive without evicting occupied audio.
- [X] T016 Exercise absent and partial features, unchanged old-peer Score fallback, Power during pending operations and stale reply disposal in `packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts`. Run T006–T009 suites and resolve foundation failures.

## Phase 3: User Story 1 - Play Blue Live with one power button (P1, MVP)

**Goal** Power a set with no Tracks and overlay cells on active Score and Clips. FR-001–004, FR-006, FR-008 and FR-011–013.

**Independent test** Use quickstart scenarios 1 and 2 in both modes. Observe one start, correct sets and unchanged ownership and output. A rejected batch starts zero rows.

### Verification

- [X] T017 [P] [US1] Cover Java ordering, identical text and structured events, processors, tempo scaling, unresolved targets, empty sets and async failure in `packages/blue-data/src/live/blue-live-trigger.test.ts`. Verify regular options and single initialization in `packages/blue-data/src/blue-live-csd.test.ts`.
- [X] T018 [P] [US1] Exercise atomic queue reservation, saturation, delayed cancellation, held and finite voices, release tails, same-pitch Score and Clip survival and exact activation retirement in `native/blue-engine/tests/cpp/test_project_input.cpp` and `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T019 [P] [US1] Reproduce the exclusive Live handover and failed join in `packages/blue-app/src/main/project-performance.integration.test.ts`. Cover zero Tracks, shared, stock-only, separate legacy flags, failed member and old engine in both modes.
- [X] T020 [P] [US1] Specify one Power control, startup cancellation, no Live startup, Recompile or Options commands, shortcut focus and restored tab selection in `packages/blue-app/src/renderer/tests/blue-live-toolbar.test.tsx` and `packages/blue-app/src/renderer/tests/blue-live-panels.test.tsx`.

### Implementation

- [X] T021 [P] [US1] Extend `packages/blue-data/src/live/blue-live-trigger.ts` to retain typed prepared NoteList rows before formatting with target provenance and stable ordering. Keep existing public behavior, processor isolation, empty-set semantics and historical flag serialization.
- [X] T022 [P] [US1] Prepare one shared catalog and a stopped live-only compatibility host without loaded timeline events in `packages/blue-data/src/score/runtime-score.ts` and `packages/blue-data/src/blue-data/csd-policy.ts`. Preserve standard Score and disk generation, globals and always-on initialization, avoid blanket turnoffs and keep legacy macros confined to live-only compatibility.
- [X] T023 [P] [US1] Extend `native/blue-engine/src/csound/RuntimeScoreHost.cpp` and `native/blue-engine/src/csound/CsoundTypes.h` with exact owned activations using applied targets, correct p1/p3, supported string arguments and holds. Enforce “Release the captured activation only.”
- [X] T024 [US1] Implement separate performance storage and receipts in `native/blue-engine/src/engine/ProjectPerformance.h` and `native/blue-engine/src/engine/ProjectPerformance.cpp`. Enforce “Admit every row together or reject the batch.” Reserve starts and cancellation capacity off callback, preserve order and prevent starvation of sequenced work.
- [X] T025 [US1] Integrate dispatch, exact cancellation, scoped release and cleanup into `native/blue-engine/src/engine/CsoundEngine.cpp`, `native/blue-engine/src/engine/CsoundEngine.h`, `native/blue-engine/src/engine/RuntimeScoreSharedSession.cpp` and `native/blue-engine/src/ipc/ZmqHandler.cpp`. Register the module and enable supported project input in `native/blue-engine/src/protocol/Capabilities.cpp`.
- [X] T026 [US1] Make `packages/blue-app/src/main/shared-project-playback.ts` prefer the shared graph, distinguish parked stock sleep from playable audio, select the compatibility preparation only when appropriate and preserve ordinary Play and incompatible-join diagnostics. Retain the original session across Stop when held.
- [X] T027 [US1] Bind `packages/blue-app/src/main/blue-live-trigger-controller.ts` to `packages/blue-app/src/main/project-performance.ts`. Capture revision and cancellation identity, resolve current installed assignments, submit once and report failed members without invalidating the document.
- [X] T028 [US1] Replace exclusive Blue Live startup in `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/blue-live-engine.ts` with Project Audio delegation. Keep temporary consumer adapters on the same captured host, retire old command handling and startup flags, and route output, meters and gates exactly once through `packages/blue-app/src/main/runtime-channel-sync.ts`.
- [X] T029 [US1] Remove legacy toggle, Recompile and Options routes from `packages/blue-app/src/main/application-menu.ts`, `packages/blue-app/src/renderer/components/menu-bar/ToolbarBlueLive.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/BlueLivePanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/blue-live/OptionsTab.tsx`. Preserve Live Code and All Notes Off.
- [X] T030 [US1] Project one readiness snapshot into `packages/blue-app/src/renderer/stores/blue-live-store.ts`, `packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx`. Preserve flush, focused trigger shortcuts, status and retry.
- [X] T031 [US1] Verify the MVP with T017–T020, `packages/blue-app/src/renderer/tests/blue-live-project-lifecycle.test.ts` and `packages/blue-app/src/main/shared-playback-parity.integration.test.ts`. Replace obsolete second-host assertions while retaining negative and startup coverage. Record SC-001 and initial SC-005 in `specs/133-share-bluelive-audio/quickstart.md`.

## Phase 4: User Story 2 - Perform and recover while editing (P1)

**Goal** Keep Repeat, hardware MIDI, Virtual Keyboard, Apply and mixer changes independent across active voices. FR-004–006 and FR-011–013.

**Independent test** Run scenario 3 and the SC-002 clock and overlap matrix. Verify exact live releases and unchanged sequenced notes.

### Verification

- [X] T032 [P] [US2] Exercise 32 fake-clock intervals, busy generation, missed deadlines, empty sets, one-click arm, saved-on restore and disarm during preparation in `packages/blue-app/src/renderer/tests/blue-live-trigger-controller.test.ts`.
- [X] T033 [P] [US2] Test duplicate pitches, device removal, velocity zero, focus changes, stale acknowledgements and quick releases in `packages/blue-app/src/renderer/tests/midi-note-router.test.ts` and `packages/blue-app/src/renderer/tests/midi-input-service.test.ts`.
- [X] T034 [P] [US2] Add 100-cycle overlapping held notes, cancellation before acknowledgement, Apply, disable, Undo, mixer changes, project swap and All Notes Off cases to `packages/blue-app/src/main/project-performance.integration.test.ts`.
- [X] T035 [P] [US2] Cover saved set edits and Repeat commit→undo→redo including identity, labels, dirty state, disarming and no spontaneous restart in `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.test.ts`.

### Implementation

- [X] T036 [P] [US2] Split authored settings from explicit arming in `packages/blue-app/src/main/blue-live-trigger-controller.ts` and `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx`. Enforce “Skip missed periods without catch-up.” Use existing typed `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` writers for authored edits.
- [X] T037 [P] [US2] Replace target/pitch coalescing with per-source presses in `packages/blue-app/src/renderer/services/midi-note-router.ts`, `packages/blue-app/src/renderer/services/midi-input-service.ts` and `packages/blue-app/src/renderer/hooks/use-midi-input-service.ts`. Preserve mapping and release all outstanding presses on disconnect.
- [X] T038 [US2] Integrate Virtual Keyboard and Focused Target or Direct Channel selection in `packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/virtual-keyboard/useVirtualKeyboardState.ts` and `packages/blue-app/src/renderer/stores/midi-routing-store.ts`. Retain original attack identity on release.
- [X] T039 [US2] Bind presses through `packages/blue-app/src/main/project-performance.ts` using `packages/blue-data/src/midi/midi-trigger-routing.ts` and accepted targets in `packages/blue-app/src/main/live-orchestra-reconciliation.ts`. Fence Apply, disconnect, late starts and cleanup. Preserve effective channel bindings during mixer revisions.
- [X] T040 [US2] Route All Notes Off and input teardown through `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/project-runtime-reconciliation.ts`. Cancel pending starts, timer and owned voices, leaving arbitrary code, Score, Clips and unowned notes alone.
- [X] T041 [US2] Run T032–T035 and `packages/blue-app/src/renderer/tests/blue-live-hardware-parity.test.ts` in both modes. Log SC-002 and any missing physical MIDI evidence in `specs/133-share-bluelive-audio/quickstart.md`.

## Phase 5: User Story 3 - Evaluate code in the running project (P1)

**Goal** Send editor-selected text directly without a playback or language restriction. FR-007–008, FR-011–013.

**Independent test** Run scenario 4 and the SC-003 matrix with valid code, malformed text, transport changes, inactive audio and a lost acknowledgement.

### Verification

- [X] T042 [P] [US3] Verify selection, line and block extraction, IME, exact whitespace, menu availability and a single failure message in `packages/blue-app/src/renderer/tests/blue-live-evaluate.test.tsx`.
- [X] T043 [P] [US3] Add isolated native tests for managed and stock performance, compiler failure, score diagnostics, channel refresh, preserved mixer callback and explicit exit to `native/blue-engine/tests/cpp/test_project_evaluate.cpp` and register in `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T044 [P] [US3] Exercise all three editor sources and four ready transport states, stale generations, inactive audio and unknown completion on disconnect in `packages/blue-app/src/main/project-evaluate.integration.test.ts`. Assert direct submissions bypass Apply and startup.

### Implementation

- [X] T045 [US3] Add the distinct live compilation and score submission route in `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/src/ipc/ZmqHandler.cpp`. Serialize with active publication and teardown. Refresh channel pointers and chain diagnostics with `native/blue-engine/src/csound/StockColdMixer.cpp`. Advertise evaluation support in `native/blue-engine/src/protocol/Capabilities.cpp`.
- [X] T046 [US3] Dispatch via `packages/blue-app/src/main/project-performance.ts` and the evaluation handler in `packages/blue-app/src/main/main.ts`. Enforce “Submit original text at most once.” Distinguish compile result, score submission, later error and uncertain completion. Preserve ordinary active engine support. No source screening or automatic retry.
- [X] T047 [US3] Remove shared playback rejection and update extracted text delivery in `packages/blue-app/src/shared/clip-playback.ts`, `packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-menu.ts`, `packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-evaluation.ts` and `packages/blue-app/src/renderer/components/workbench/panels/editors/use-code-evaluation.ts`. Preserve focus and include Csound diagnostics once in Output.
- [X] T048 [US3] After MIDI and evaluation migrate, remove any obsolete Live client, renderer methods and subscriptions in `packages/blue-app/src/main/blue-live-engine.ts`, `packages/blue-app/src/main/main.ts`, `packages/blue-app/src/preload/preload.ts` and `packages/blue-app/src/renderer/types/global.d.ts`. Replace obsolete expectations in `packages/blue-app/src/renderer/tests/blue-live-recompile.test.tsx` and `packages/blue-app/src/renderer/tests/blue-live-engine.test.ts`. Run T042–T044 and record SC-003 in `specs/133-share-bluelive-audio/quickstart.md`.

## Phase 6: User Story 4 - Hear a Piano Roll pitch while editing (P2)

**Goal** Audition the actual roll instrument on key press, note press, draw and pitch change. FR-005–006 and FR-009–013.

**Independent test** Run scenario 5 and SC-004 in all three pitch modes. Verify one edit per commit, no edit on cancel, correct routing and silence when cold.

### Verification

- [X] T049 [P] [US4] Add Java-derived expectations for frequency, pitch class, MIDI, transposition, tuning, fields, individual templates, malformed values and unchanged normal output to `packages/blue-data/src/sound-objects/piano-roll-audition.test.ts`.
- [X] T050 [P] [US4] Cover timeline, Clip, Live cell, Instance and library references, Track remapping, revision changes, current Apply and missing assignments in `packages/blue-app/src/main/piano-roll-audition.test.ts`.
- [X] T051 [P] [US4] Test all four gestures, ten same-row moves, grabbed index, rapid reversal, exclusions, lost capture and silent edits in `packages/blue-app/src/renderer/tests/pianoroll-parity.test.ts`. Verify Add note and Edit notes commit→undo→redo, labels, fields, order, references, dirty state and cancelled preview restoration in `packages/blue-app/src/renderer/tests/gesture-history-integration.test.tsx`.
- [X] T052 [P] [US4] Add browser coverage for pointer and keyboard input, release outside the panel, blur, Escape, same-pitch MIDI overlap, unmount and unavailable audio in `packages/blue-app/src/renderer/browser/project-performance.browser.test.tsx`.

### Implementation

- [X] T053 [P] [US4] Factor detached single-note template expansion in `packages/blue-data/src/sound-objects/piano-roll.ts`. Reuse default fields, discrete rounding, raw roll pitch and template overrides. Surface malformed preview data explicitly. Export only the required portable operation through `packages/blue-data/src/index.ts`.
- [X] T054 [P] [US4] Implement the disposable header and canvas gesture owner in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/PianoRollAudition.ts`. Enforce “Only the newest pitch may start.” Deduplicate row changes, ignore scroll replay, handle end before acknowledgement and keep cold gestures silent.
- [X] T055 [US4] Resolve the editor and placement in `packages/blue-app/src/main/piano-roll-audition.ts` using `packages/blue-app/src/shared/project-editor/snapshot-score-editor.ts`, `packages/blue-data/src/score/score-generation-options.ts` and installed assignments. Preserve Track context across references, validate stale indices and target readiness and bypass unrelated MIDI focus.
- [X] T056 [US4] Connect preview begin, replace and end through `packages/blue-app/src/main/ipc/project-performance.ts` and `packages/blue-app/src/main/project-performance.ts`. Fence asynchronous tuning resolution in `packages/blue-app/src/main/tuning-scale-dependencies.ts`, release only the captured token and surface one scoped failure.
- [X] T057 [US4] Share pointer-to-pitch conversion and keyboard press/release handling in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/PitchHeader.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/NoteCanvasMouseListener.ts`. Use the grabbed note on moves and creation defaults on draw. Preserve existing draw-duration semantics.
- [X] T058 [US4] Settle on pointer up, cancellation, capture loss, editor invalidation and teardown in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/pianoroll/PianoRollCanvas.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx`. Leave project writes on their existing typed gesture path.
- [X] T059 [US4] Verify the heard pitch, fields, p1/p3, routing, release tails, cold behavior and concurrent Score and Clip retention in `packages/blue-app/src/main/project-performance.integration.test.ts`. Run T049–T052 and record SC-004 in `specs/133-share-bluelive-audio/quickstart.md`.

## Phase 7: Polish and cross-cutting validation

- [X] T060 [P] Compare the full deterministic matrix against independently generated single disk CSDs in `packages/blue-app/src/main/project-performance-parity.integration.test.ts`. Follow `specs/133-share-bluelive-audio/contracts/verification.md`, including unchanged normal exports, 44.1 and 48 kHz, an alternate supported configuration, earlier definitions and tails. Assert actual frames and PCM, not elapsed performance.
- [X] T061 [P] Audit membership, owner death, late commands, malformed messages and memory cleanup in `packages/blue-app/src/main/engine-session-ownership.integration.test.ts` and `packages/blue-app/src/main/project-runtime-reconciliation.test.ts`. Cover device loss and replacement, detached windows, prior sidecars and old-client negotiation.
- [X] T062 [P] Run keyboard, IME and focus workflows for the unified toolbar, Repeat, errors and gesture cancellation in `packages/blue-app/src/renderer/browser/project-performance.browser.test.tsx`. Include accessibility names, inactive controls, detached windows and live announcements.
- [X] T063 [P] Update `docs/manual/blue-live.qmd`, `docs/manual/piano-roll.qmd`, `docs/manual/orchestra.qmd`, `docs/manual/shortcuts.qmd` and `docs/blue-engine.md`. Replace obsolete imagery when needed. Document direct evaluation consequences, manual Power, legacy options, macros, ownership, fallback and parity boundaries.
- [X] T064 Wire all three new real-engine suites using BLUE_REQUIRE_SHARED_PLAYBACK_TESTS and the registered native tests into `.github/workflows/audio-clip-correctness.yml`. Require actual case counts on all three platforms with stock Csound. Retain pinned old-peer coverage and functional workloads in ordinary CI. Do not add speed gates.
- [X] T065 Run package tests, Chromium, native integration, type checks, data API docs, workspace tests, lint, builds, manual and whitespace checks from `specs/133-share-bluelive-audio/quickstart.md`. Record SC-005 results, failures and skips with runtime and artifact identities.
- [ ] T066 Execute SC-006 and the packaged device walkthrough in `specs/133-share-bluelive-audio/quickstart.md`. Cross-reference pending native MIDI, IME, assistive technology, physical audio and candidate evidence in `docs/desktop-audio-qualification.md`. Preserve release checks until their evidence exists.

## Dependencies and execution order

### Phase dependencies

T001 precedes T002–T004. T005 settles probe results before T006–T009. Agree the wire vectors and session model before T010–T013. T014–T016 integrate the foundations. Each story starts with its verification group. Finish all four stories before T060–T063. T064 precedes T065 and candidate sign-off T066.

### Story dependencies

US1 establishes the working input path. US2 and US4 use it independently. US3 can start its isolated tests and direct compiler work after T016. Complete US1 before switching editor routing and US2 before removing the last adapters in T048. Merge shared files in order, especially the native handler, main composition root, performance owner, integration suite and quickstart.

### Parallel examples

- **US1** Run T017–T020 together. Then split batch preparation T021, startup T022 and activation work T023. Join them for T024–T031.
- **US2** Run T032–T035 together. Split Repeat T036 and MIDI source identity T037, then integrate release and panic.
- **US3** Run T042–T044 together. One owner changes the Csound boundary while another checks renderer fixtures. Serialize shared command definitions with US1.
- **US4** Run T049–T052 together. Split pure generation T053 and gesture handling T054 before attaching both to the app.

## Implementation strategy

**MVP** Deliver through T031. Demonstrate both the legacy set and layered case before extending inputs. No second realtime engine is acceptable during migration.

**Incremental delivery** Complete MIDI and Repeat, direct code evaluation and Piano Roll gestures in independently verified increments. Retain the first failing cases. Integrate the final parity and desktop matrix before marking implementation complete.

**Parallel team strategy** Assign disjoint test or module groups within each ready phase. Keep one integration owner for protocol numbering, callback safety, session ownership, shared UI files and evidence review.

## Phase 8: Convergence

- [X] T067 Fence renderer panic and note input to the observed Project Audio session and verify replacement rejection per FR-006 (partial)
- [X] T068 Handle rejected receipt reads without retaining automatic uses or affecting replacement sessions per FR-002 (partial)
- [X] T069 Limit Live-only fallback to incompatible startup scores, check engine support and guard direct joins per FR-013 (partial)
- [X] T070 Exercise automatic startup and transport Stop during a delayed Live batch on the real sidecar in both lifetimes per US1/AC3 (missing)

## Phase 9: Convergence

- [X] T071 Scope the trigger preparation slot to its audio session and cancellation epoch, and exercise replacement before old preparation completes per FR-006 (partial)

## Phase 10: Convergence

- [X] T072 Explain unavailable Evaluate shortcuts once without submitting or flashing code, and test keyboard and composition behavior in Chromium per US3/AC3 and FR-011 (partial)
- [X] T073 Preserve uncertain delivery on ordinary realtime Evaluate and distinguish compilation, submission and rejection without resending per FR-007 and T046 (partial)

## Phase 11: Selected Piano Roll chords

- [X] T074 [US4] Capture direct overlaps on press, preserve the full group edit and verify pitch changes, exclusions and cancellation in the renderer and Chromium.
- [X] T075 [US4] Resolve each note from the original roll in main and submit one atomic batch with an independent owner. Check replacement, failure, disconnect and stale work.
- [X] T076 [US4] Verify simultaneous chord attacks, transposition, individual fields and scoped release in both audio modes on the real engine. Update the manual and SC-004 evidence.

## Phase 12: Pre-generated SoundObjects

- [X] T077 [US1] Specify FR-014, FR-015 and SC-007 and test generated Score parity, identity, invalid output, pickup timing and on-load dependencies in @blue/data. Check Java behavior and licensing.
- [X] T078 [US1] Prepare detached JavaScript, JMask, PatternObject and TrackerObject events using the existing shared Score traversal and bounded event provenance. Accept silent Comment objects.
- [X] T079 [US1] Connect preparation to SharedProjectPlayback with cancellation and revision checks. Verify Power, Play, Stop, replay and simultaneous Live input on the real engine.
- [X] T080 [US1] Verify 01.blue in memory, run workspace checks and API docs, update the manual and record the extension strategy and outstanding boundaries.

## Phase 13: Convergence

- [X] T081 Reuse generated notes when extending the audio reader window for the installed Score revision. Test that backward seek preparation cannot change random or stateful phrases per FR-015 (partial).

## Phase 14: Adding a Piano Roll during scripted playback

- [X] T082 [US1] Distinguish fixed BlueSynthBuilder startup helpers from authored events, exclude private targets, and verify real-time roll insertion, Stop and replay in one session with the portable test and `rhythmic/01.blue` (FR-003, FR-014, US1 scenario 6).

## Phase 15: Shared preparation review

- [X] T083 [US1] Initialize QuickJS for enabled Arrangement and Track instruments, share on-load definitions, and reuse instrument bodies on retries and reader extensions. Verify the first Play with a Track Piano Roll on the native engine (FR-014, FR-015).
- [X] T084 [US1] Preserve the original document revision and reader request across asynchronous Score preparation. Test superseding edits and seeks before media preflight and preserve admitted reader ownership (FR-015).
