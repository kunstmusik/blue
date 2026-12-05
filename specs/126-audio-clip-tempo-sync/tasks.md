# Tasks — AudioClip import and tempo sync

**Input** [Specification](spec.md) · [Plan](plan.md) · [Research](research.md) · [Data model](data-model.md) · [Contracts](contracts/) · [Quickstart](quickstart.md)

All paths below are relative to the repository root. Each [P] task can run beside the other marked tasks in its phase after the stated prerequisites. Verification tasks begin with a failing or baseline-preserving assertion and are rerun after implementation.

## Phase 1 — Setup

Establish reproducible evidence from the current branch and Java loader before editing production code.

- [X] T001 [P] Add `scripts/generate-audio-clip-sync-fixtures.mjs` to generate original deterministic mono bursts, a continuous tone, drum attacks, correlated/opposite-polarity and asymmetric stereo, and a long source with distinct excerpt/guard signals at 44.1/48 kHz. Print its temporary output directory, fixture parameters and checksums for the quickstart and tests.
- [X] T002 [P] Capture native timing, historical aliases/defaults and migrated Audio Layer round trips from the pinned Java revisions in `packages/blue-data/src/migration/migrate-audio-layers-to-tracks.test.ts`, `packages/blue-data/src/score/timeline-xml-acceptance.test.ts`. Keep native XML/CSD baselines, source repetition and typed duration fixtures for later comparisons.

## Phase 2 — Foundation

Establish the shared AudioClip contract. Run these checks through canonical project and standalone roots before either UI story relies on it.

- [X] T003 [P] Create `packages/blue-data/src/score/audio/audio-clip-timing.test.ts` for BPM/beat-count equivalence, finite input, source/beat units, right/left trims, changing mode, stable rates, end-exclusive precision and native trim at a nonzero position/120 BPM. Reproduce the existing beat-to-second error before correcting it.
- [X] T004 [P] Add acceptance/rejection, canonical re-save, independent-copy and atomic import tests in `packages/blue-data/src/serialization/xml-owner-root-contract.test.ts`, `packages/blue-data/src/clips/clips-xml.test.ts`, `packages/blue-app/src/shared/project-editor/sound-object-clipboard.test.ts` (create the clipboard test). Include both XML aliases, orphan roots, unknown/duplicate/contradictory timing and well-formed offline audio.
- [X] T005 [P] Cover a typed timing edit on an existing timeline item and an existing bin with commit→undo→redo in `packages/blue-app/src/main/clips-direct-authoring-history.test.ts`, `packages/blue-app/src/main/project-history-patch-classification.test.ts`. Assert source identity, local start, dirty state, scope and zero entries on cancel or stale target.
- [X] T006 Implement the pure mapping and validation in `packages/blue-data/src/score/audio/audio-clip-timing.ts`. “S and E are finite seconds with 0 ≤ S < E.” “Mode is original or sync.” “B is finite and positive when present. Sync requires B.” “Bounded Original duration is E − S seconds. Synced duration is (E − S) × B / 60 beats.” Use one authoritative BPM and retain calibration on a switch to Original.
- [X] T007 Extend `packages/blue-data/src/score/audio/audio-clip.ts` with optional excerpt ownership, copy-by-value, canonical XML and atomic parsing in the existing class loader. “Excerpt version is 1.” Enforce the closed attribute/child contract and duration tolerance in `specs/126-audio-clip-tempo-sync/contracts/project-xml.md`. Preserve unbounded native XML. Correct edited native edge limits/seconds at absolute project positions and preserve their existing typed time base. Document any public units and operations.
- [X] T008 Expose owner-aware editor fields and atomic fit/mode/trim/slip intents in `packages/blue-app/src/shared/project-editor/contract.ts`, `packages/blue-app/src/shared/project-editor/snapshot-score-editor.ts`, `packages/blue-app/src/shared/project-editor/patch-score.ts`, `packages/blue-app/src/shared/project-editor/patch-score-objects.ts`. Route semantic history through `packages/blue-app/src/main/project-history-patch-algebra.ts`, `packages/blue-app/src/main/project-history-bsb.ts`. “A bin item starts at local beat zero.” “Each fade is finite and nonnegative. Their sum must fit the full authored pass in output seconds.” Reject stale edits and settle previews once.

## Phase 3 — User Story 1 — Stretch on the Score timeline (P1, MVP)

fit and trim an AudioClip directly on a timeline, including a zero-scene project.

**Independent test.** Fit four 120 BPM beats at 90 and 150 BPM from Score only. Compare live Score, disk render and a separately launched exported CSD, including a halfway seek.

- [X] T009 [P] [US1] Add real stock-Csound tests in `packages/blue-data/src/score/audio/audio-clip-stretch.integration.test.ts` for bounded stereo/mono, mismatched source/output rates, offset and mid-entry sentinels, pitch/duration, asymmetric channels and cold-start clicks. First demonstrate the unconditioned-loop regression. Retain percussive onset and 32-pass seam/RMS checks from the quickstart.
- [X] T010 [P] [US1] Add window, tempo-source and numeric generation tests in `packages/blue-data/src/blue-data/csd-policy.test.ts`, `packages/blue-data/src/score/track/track-audio-playback.test.ts`. Include disabled project tempo + Global Score, nonzero seeks, endless-render sentinel, equal points, a step at either boundary, a straddling ramp, inaudible bins, processors, and both panning/output paths.
- [X] T011 [P] [US1] Add Score-only Fit, numeric-vs-pointer trim, moving vs slipping, keyboard, cancellation and selection-change tests in `packages/blue-app/src/renderer/tests/audioclip-score-object-editor.test.tsx`, `packages/blue-app/src/renderer/tests/track-layer-group-canvas.test.tsx`. Exercise a project with zero scenes and a closed Clips panel.
- [X] T012 [P] [US1] Add host preflight/export tests in `packages/blue-app/src/main/audio-layout-preflight.test.ts`, `packages/blue-app/src/main/csd-export.test.ts`, `packages/blue-app/src/main/render-to-disk.test.ts`, `packages/blue-app/src/main/csd-generation.test.ts`. Check original-media references, old output preservation on error, unplaced bins, missing/changed media, panning disabled, native Windows paths and observation-only I/O.
- [X] T013 [P] [US1] Add owner-bound waveform/cache tests in `packages/blue-app/src/renderer/tests/waveform-cache-lifecycle.test.ts`, `packages/blue-app/src/main/audio-file-access.test.ts`, `packages/blue-app/src/renderer/browser/waveform-canvas.browser.test.tsx`. Use identical relative names in distinct Score/Clips roots after Save As. Assert correct source, fade projection and cancellation of stale responses.
- [X] T014 [US1] Create the portable bounded GEN01/mincer recipe in `packages/blue-data/src/score/audio/audio-clip-stretch.ts`. Read only the source frames in [S,E), support the verified stereo form at different rates, pre-roll within guards, preserve level/phase and condition seams within the exact output period. Qualify the recipe against the original-media, cold-loop and pitched/percussive fixtures before enabling it.
- [X] T015 [US1] Derive the effective half-open synced interval and source/envelope offsets in `packages/blue-data/src/blue-data/csd-policy.ts`, `packages/blue-data/src/utilities/csd-render.ts`, `packages/blue-data/src/score/audio/audio-clip-timing.ts`. Honour the emitted enabled-project or Global Score clock, render rebasing and excluded/muted content. Reject unprovable tempo or processor mappings only for affected synced events.
- [X] T016 [US1] Wire the qualified recipe into standard Score and standalone CSD generation in `packages/blue-data/src/score/track/track-audio-playback.ts`, `packages/blue-data/src/score/audio/playback-instrument-orc.ts`. Load distinct tables at initialization, bound their sizes, use frame-accurate excerpt entry and output-time fades exactly once, and preserve legacy, panned, mono and stereo Track routing.
- [X] T017 [US1] Extend `packages/blue-app/src/main/audio-layout-preflight.ts`, `packages/blue-app/src/main/csd-generation.ts`, `packages/blue-app/src/main/render-to-disk.ts`, `packages/blue-app/src/main/csd-export.ts` for actual intersecting synced timeline sources on playback/render/export. “Verified media has one or two channels and includes all selected frames.” Preserve no-I/O/observation-only rules and return clip-specific recovery before file replacement or playback start.
- [X] T018 [US1] Key source peak data by owner/session/actual media identity in `packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/waveform-cache.ts`, `packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/WaveformBody.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/AudioClipBar.tsx`, `packages/blue-app/src/main/audio-file-access.ts`. Show stable source and musical rulers/overlays across an anchored tempo change. Clear old work on owner/media changes.
- [X] T019 [US1] Add the shared excerpt, waveform, downbeat, BPM/beat-count and speed controls to `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx` and a directly discoverable timeline Fit action to `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx`. Use accessible numerical controls and host-document popup conventions. Hide timeline Start for bin-owned audio.
- [X] T020 [US1] Route ordinary edge drags, numeric duration and existing slip gestures through the canonical source-aware operations in `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx`. Preview once, settle one edit, preserve source bounds on moves, and restore on cancel, lost capture or selection change.
- [X] T021 [US1] Execute the zero-scene 90/150 BPM Score-only scenarios and the independent exported CSD with original media and no private cache. Record measurements and history results for US1 in `specs/126-audio-clip-tempo-sync/quickstart.md`.

## Phase 4 — User Story 2 — Import audio directly into a bin (P1)

author and play a native-speed audio bin without an intermediate timeline object.

**Independent test.** Exercise all three import entry points on an empty, Stop and populated bin with exact undo/redo and failed/cancelled imports. Shared editor controls are exercised on the imported target.

- [X] T022 [P] [US2] Expand `packages/blue-app/src/main/file-manager-service.test.ts`, `packages/blue-app/src/main/score-object-file-operations.test.ts` with actual WAV/AIFF probes, unsupported formats, empty/Stop/occupied targets, failures after copy, stale destinations, concurrent adoption by a Score import and rollback/redo of managed media.
- [X] T023 [P] [US2] Extend serializable ingress tests in `packages/blue-app/src/shared/file-manager.test.ts` and add `packages/blue-app/src/preload/audio-clip-import.test.ts` for OS File Manager and picker intents, one file only, typed outcome and initiating window/project identity. Cover malformed targets without disk effects.
- [X] T024 [P] [US2] Add pointer, keyboard, invalid drop and detached picker/owner cases to `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`. Assert completion opens the bin’s audio editor, cancellation/target change preserves old occupant and no Score item appears.
- [X] T025 [US2] Define typed bin import requests/results and validate them in `packages/blue-app/src/shared/file-manager.ts`, `packages/blue-app/src/preload/preload.ts`, `packages/blue-app/src/renderer/types/global.d.ts`, `packages/blue-app/src/main/main.ts`. Carry session, expected revision, scene/group/Track and expected bin. Bind the picker to the initiating host window and discard work for a closed or replaced owner.
- [X] T026 [US2] Extend `packages/blue-app/src/main/file-manager-service.ts`, `packages/blue-app/src/main/score-object-file-operations.ts`, `packages/blue-app/src/main/audio-file-metadata.ts`, `packages/blue-app/src/main/clip-media-paths.ts` to probe real mono/stereo files, respect managed copy vs reference and the owner media base, and serialize shared-copy adoption through rollback. Retain the wider native Score drop policy and successfully adopted files across Undo.
- [X] T027 [US2] Publish the verified item via the existing bin replacement/history path in `packages/blue-app/src/shared/project-editor/patch-clips.ts`, `packages/blue-app/src/main/file-manager-service.ts`. Install one native One-shot at zero local start, atomically restore empty/Stop/clip on Undo, and recheck current project, revision and occupant before final publication.
- [X] T028 [US2] Connect OS and File Manager drops and a keyboard-operable file-picker menu action in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/tools/file-manager/file-manager-drag-drop.ts`. Reuse owner-aware editor targeting and surface validation/rollback diagnostics in the initiating workbench.
- [X] T029 [US2] Run the import matrix including references, managed files, same-name media after Save As, an in-flight replacement, and independent editing after Undo/Redo in `packages/blue-app/src/main/missing-audio-assets.test.ts`, `specs/126-audio-clip-tempo-sync/quickstart.md`. Capture a successful workflow in both window hosts.

## Phase 5 — User Story 3 — Perform and arrange synced audio (P2)

preserve the same source beat through launch, hot edits, copying and placement.

**Independent test.** Load a pre-authored synced scene, use all three entry modes, switch/edit during playback, and compare a whole and zero-fade partial placement with direct timeline audio.

- [X] T030 [P] [US3] Add dry-preparation lifecycle tests in `packages/blue-app/src/main/clip-stretch-preparation.test.ts` for deduplication, fingerprint invalidation, atomic file readiness, changed media, cancellation, private-job isolation, rejected/superseded work and Windows cleanup after readers close.
- [X] T031 [P] [US3] Extend `packages/blue-app/src/main/clip-playback.test.ts`, `packages/blue-data/src/clips/clip-playback.test.ts` with different-length synced clips, 32 absolute wraps, simultaneous scene readiness, both legato phases, failed/late audio edits, One-shot snapshots, Stop and project replacement. Assert cached orchestra identity survives a newly requested file/ratio.
- [X] T032 [P] [US3] Add whole and prefix copy/placement cases in `packages/blue-data/src/clips/clip-copy.test.ts`, `packages/blue-data/src/clips/scene-placement.test.ts`, `packages/blue-app/src/main/clips-placement-history.test.ts`, `packages/blue-app/src/renderer/tests/score-clipboard.test.ts`. Compare file, rate, fades, offsets, independent IDs and dirty state after transfer/undo/reopen. Prove a blocked faded partial or overlap inserts nothing.
- [X] T033 [P] [US3] Add an audible multi-Track entry, phase, release and 32-wrap scenario with verified derived PCM in `native/blue-engine/tests/cpp/test_csound_integration.cpp`. Compare the asymmetric stereo and beat sentinels with direct Score output. Keep audio-sample assertions in ordinary correctness CI where stock Csound is available.
- [X] T034 [US3] Implement the private preparation/lease coordinator in `packages/blue-app/src/main/clip-stretch-preparation.ts` using `packages/blue-app/src/main/engine-runtime.ts` one-shot performance execution and the common recipe. Use unique temporary paths, exact frame/format verification, atomic publication, deduplication by content/rate/recipe, request cancellation and an operation ID independent of user render/freeze.
- [X] T035 [US3] Adapt `packages/blue-data/src/clips/clip-playback.ts`, `packages/blue-data/src/score/track/track-audio-playback.ts`, `packages/blue-app/src/main/clip-playback.ts` to stage only selected synced sources and substitute the ready dry file through existing numeric reader events. Address zero-based output-file seconds at legato entry, apply fades/mix once, preserve One-shot/Loop length, and keep private paths outside canonical state.
- [X] T036 [US3] Bind job generations, pending requests and published leases to the owning performance in `packages/blue-app/src/main/clip-playback.ts`, `packages/blue-app/src/main/clip-stretch-preparation.ts`. Adopt the latest ready edit at a wrap, retain outgoing audio on failure, invalidate stale jobs on stop/source removal, and release published derivatives only after engine readers close. Retry deferred unlinks safely.
- [X] T037 [US3] Preserve calibrated values in `packages/blue-data/src/clips/clip-copy.ts`, `packages/blue-data/src/clips/scene-placement.ts`, `packages/blue-app/src/shared/project-editor/sound-object-clipboard.ts`, `packages/blue-app/src/main/clip-media-paths.ts`. Materialize a zero-fade prefix by shortening E and musical duration at the existing B. Keep whole-copy fade curves and reject unrepresentable partials atomically in preview and commit.
- [X] T038 [US3] Run the three launch modes and the mixed-length scene against the placed Score, including relink, hot edit/Undo, stale Stop and a concurrent user render. Record durations, audible phases and file-retention evidence for US3 in `specs/126-audio-clip-tempo-sync/quickstart.md`.

## Phase 6 — Polish and cross-cutting validation

Qualify the supported surfaces and document the controls and their limits.

- [X] T039 [P] Update `docs/manual/score.qmd`, `docs/manual/clips.qmd` with a zero-scene timeline Fit example, direct bin import, original vs synced trimming, per-clip loop lengths, supported media/tempo diagnostics and relink/undo behavior.
- [X] T040 [P] Verify public TSDoc for affected AudioClip timing types, snapshots and units in `packages/blue-data/src/score/audio/audio-clip.ts`, `packages/blue-data/src/score/audio/audio-clip-timing.ts`, `packages/blue-data/docs/supporting-types.ts`. Run the package’s strict API documentation build and expose only deliberately public contracts.
- [ ] T041 Run the workspace, host/renderer typechecks, builds, browser/native correctness commands and clean-export checks in `specs/126-audio-clip-tempo-sync/quickstart.md`. Repeat key file and audio paths on macOS, Windows and Linux. Record actual runtime availability, sample measurements, stereo/listening/32-wrap outcomes and any outstanding failures separately from optional wall-time measurements.

## Requirement coverage

| Spec requirement | Implementation and acceptance tasks | Outcomes |
| --- | --- | --- |
| FR-001, FR-003, FR-005 — direct timeline Fit, shared editor and trims | T003, T006–T008, T011, T013, T018–T021, T028 | SC-001, SC-006 |
| FR-002, FR-011 — verified import, atomic project edits and cancellation | T005, T008, T011, T022–T029, T032, T036–T038 | SC-002, SC-005, SC-006 |
| FR-004, FR-006, FR-013 — uniform fit, source/fade phase and audible output | T006–T007, T009–T010, T014–T017, T021, T031, T033–T038, T041 | SC-001, SC-003, SC-006 |
| FR-007, FR-009 — standard Score, standalone CSD and audible tempo intervals | T010, T012, T015–T017, T021, T041 | SC-001, SC-005 |
| FR-008, FR-010 — launcher phase, live revision and editable placement | T030–T038 | SC-003, SC-004 |
| FR-012 — historical XML, missing media and class-local compatibility | T002, T004, T007, T017, T029, T032, T040–T041 | SC-005 |

## Dependencies and execution order

- T001–T002 provide fixture and historical evidence. T003–T005 cover independent boundaries. Complete T006–T008 before integrating editor or import mutations.
- US1 is a complete timeline MVP. After the foundation, US2 can deliver native bin import alongside the Score generation work. Coordinate the shared editor targets. US2 uses US1’s shared controls for its final editor check.
- US3 consumes the qualified stretch recipe and canonical controls from US1. Its tests can use a pre-authored bin independently of the US2 UI. Run the direct-import-to-performance acceptance after both earlier stories.
- Within each story, run the marked tests in parallel, then integrate the dependent production changes in task order. Complete all three story checks before final cross-platform qualification.

## Parallel examples by story

- **US1** — T009–T013 can develop the acoustic, clock, interaction, host and waveform tests in separate files. T014 and T015 address separate DSP and clock production files once the corresponding tests exist.
- **US2** — T022–T024 cover service/rollback, wire validation and browser interactions independently.
- **US3** — T030–T033 cover the private worker, publication, placement and real-engine audio independently.

## Implementation strategy

Deliver T001–T021 first for a usable timeline AudioClip with zero scenes. Add direct import through T029. Use a seeded scene to qualify performance and transfer through T038, then finish documentation, public API and release evidence. A data-model or tone-only pass establishes neither stereo/transient quality nor the audible seam result. Keep failed qualification work open.

## Phase 7: Convergence

- [X] T042 Calculate each bounded Original-speed scene placement at its actual destination tempo and starting beat, including successive loop copies, partial prefixes and the inferred scene end. Make preview and commit agree with the audible Score intervals and reject the whole batch on a collision. Cover the two-second clip placed at beat 8 after a change from 60 to 120 BPM, including an existing item at beat 11, per FR-010, FR-006 and US3/AC4 (contradicts).
- [X] T043 Keep prepared files scoped to their edit until their revision can reach native readers. Release all unsent products when a newer edit interrupts the per-Track retry after a mixed scene preparation fails. Keep files whose revisions may have reached the engine alive through reader shutdown. Test two active Tracks, zero dispatched replacements and immediate release of the superseded file per FR-008, US3/AC3 and T036 (partial).
- [X] T044 Show the audible fade-in and fade-out positions on the shared AudioClip excerpt waveform for both Score and bin owners. Map output-second fades through the current excerpt and speed, preserve the numerical alternative, and test Original and Sync with nonzero source offset and distinct project tempos per FR-005, FR-006 and T018 (partial).

## Phase 8: Convergence

- [X] T045 Fix direct Score output for unbounded Original AudioClips with the mixer disabled. Give the Track reader distinct, initialized output signals, retain the project's channel and panning rules, and verify standard and disk/export output on stock Csound with mono and asymmetric stereo recordings. Cover stereo panning's compilation failure and opposite-polarity channels becoming identical with panning off per FR-006, FR-012 and US1/AC4 (contradicts).
- [X] T046 Align the Score bar, waveform, edge limits and fade gestures with the effective playback clock at the item's actual start and end. Check the Clips bin's displayed length against its launcher clock as well. At Global Score 120 with the project tempo map disabled, a bounded two-second Original clip at beat 8 must occupy beats 8–12 and a 0.25-second fade must occupy half a beat. Cover pointer commit, Undo and Redo, and retain the existing time bases and gate behavior of historical AudioClips per FR-001, FR-005, FR-006 and US1/AC2 (contradicts).
- [X] T047 Qualify a Unicode-named original recording on released Windows stock Csound through both the independent exported Score CSD and private Clips preparation. Use a representation the stock reader can open for supported names, keep the original source portable and private cache files out of exports, and diagnose genuinely unrepresentable paths before publishing output. Keep the `Töm $1 Room.wav` regression and verify actual rendered audio on Windows per FR-006, FR-007, SC-001 and the plan's host-path gate (partial).

## Phase 9: Convergence

- [X] T048 Supply verified source metadata and playback paths for bounded timeline AudioClips when `blue-cli compile` emits a standard or disk CSD with mixer panning on or off. Preserve legacy unbounded behavior and exclude bin-only media. Cover valid original recordings, platform file names and failed media validation preserving existing output. Run an exported CSD against its original recording per FR-006, FR-007 and US1/AC3 (partial).
