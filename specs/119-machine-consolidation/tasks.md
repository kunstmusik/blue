---

description: "Dependency-ordered implementation tasks for Machine consolidation"
---

# Tasks: Machine Consolidation

**Input**: `specs/119-machine-consolidation/plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/`, and `quickstart.md`

**Verification**: Keep correctness, resource counts, and generator evaluation counts in ordinary tests. The existing opt-in performance policy remains in `docs/performance-testing.md`; this feature adds no speed budget. Reproduce regressions before implementation where the harness permits. Paths below are relative to the worktree root.

**Format**: `[P]` marks tasks with no dependency on incomplete tasks and no shared files within the indicated parallel group. Story labels identify the independently verifiable increment.

## Phase 1: Setup

- [X] T001 Review `LICENSING.md`, affected package licenses, notices, metadata and source headers; record any new provenance or obligations in `specs/119-machine-consolidation/research.md` before incorporating material, using Java source only as behavioral evidence and original code within existing scopes.
- [X] T002 Capture baseline `8c88872e` outputs and original input bytes for the inventory in `specs/119-machine-consolidation/quickstart.md`, using original portable fixtures for CI and noting the supplemental Java comparison in `specs/119-machine-consolidation/research.md`.

## Phase 2: Foundational prerequisites

**Purpose**: Preserve accepted state before any new reader is activated; establish one canonical authored owner and the existing document/runtime boundaries.

- [X] T003 Add regression cases for unmatched accepted parameters, bank/XY mappings, exact decimal resolution, metadata, independent locks and identity across synchronization, history copy and duplication in `packages/blue-data/src/instruments/blue-synth-builder.test.ts` and `packages/blue-data/src/instruments/blue-synth-builder/blue-synth-builder-clone-safety.test.ts`.
- [X] T004 Fix parameter synchronization and copy to retain accepted unmatched definitions, add missing widget mappings without replacing existing IDs, and delete only mappings explicitly removed by an edit in `packages/blue-data/src/instruments/blue-synth-builder.ts`; make T003 pass before enabling legacy conversion.
- [X] T005 Define the canonical Machine model and one shared BSB template in `packages/blue-data/src/sound-objects/machine.ts`: template rule “Always present, including when private emission is disabled.”; outputMode AUDIO/SCORE/BOTH rule “Factory default AUDIO. Sole owner of audio/custom-score activation.”; scoreMode CSOUND_SCORE/SCRIPT rule “Used in SCORE/BOTH; retained in AUDIO. New retained default SCRIPT.”; languageType PYTHON/JAVASCRIPT/CLOJURE/EXTERNAL rule “Used only in SCRIPT. New inactive setting reuses ObjectBuilder's PYTHON default.”
- [X] T006 Complete authored fields in `packages/blue-data/src/sound-objects/machine.ts`: code and noteText each “Retained exactly when inactive.”; commandLine “Retained even when the selected mode does not execute it.”; comment “Separate from template name/comment.” Retain inherited placement, timing, repeat, processor and mute fields; derive capabilities without redundant flags.
- [X] T007 Add model/copy tests in `packages/blue-data/src/sound-objects/machine.test.ts` for defaults, one template and shared control/preset ownership, inactive content and identity preservation, independent duplication and authored timing versus effective Audio behavior.

**Checkpoint**: T003–T007 pass before conversion is registered. Main owns the active project; generated bindings and renderer session state remain disposable, and host APIs stay outside `@blue/data`.

## Phase 3: User Story 1 — Open existing projects as Machines (P1)

**Goal**: Convert accepted legacy projects and independent resources without loss or changed musical behavior.

**Independent test**: Load legacy Sound and ObjectBuilder acceptance inputs, inspect references and content, render, save and reopen, then compare events and routing to the corrected baseline; invalid inputs leave active state untouched.

### Verification

- [X] T008 [P] [US1] Add canonical and legacy XML contract tests in `packages/blue-data/src/sound-objects/machine-xml.test.ts` for exact Machine aliases, required singleton members, valid enums, both legacy spellings, historical defaults, conflicting forms, unknown/duplicate members and contextual diagnostics.
- [X] T009 [P] [US1] Add conversion/copy/idempotence tests in `packages/blue-data/src/sound-objects/common-xml-compatibility.test.ts` for whitespace, names/comments, locks, enabled metadata, controls, presets, parameters, IDs, exact resolution, authored timing, independent XML ownership and project-migration composition.
- [X] T010 [P] [US1] Add standalone, library, frozen, Live and shared-reference/cycle acceptance tests in `packages/blue-data/src/sound-objects/sound-object-library.test.ts` and `packages/blue-data/src/sound-objects/frozen-sound-object.test.ts`, including failed candidate publication.
- [X] T011 [P] [US1] Add atomic project/library/BlueShare import failure and source preservation cases in `packages/blue-app/src/main/unified-library/blueshare-resource-acceptance.test.ts` and `packages/blue-app/src/main/unified-library/failure-isolation.test.ts`.

### Implementation

- [X] T012 [US1] Implement strict canonical Machine reading/writing and validated legacy Sound/ObjectBuilder mapping in `packages/blue-data/src/sound-objects/machine-xml.ts` according to `specs/119-machine-consolidation/contracts/machine-xml.md`; preserve inactive timing through an authored-timing view, never via duplicate raw shadow state.
- [X] T013 [US1] Convert at shared resource dispatch after the existing concrete readers validate and before references are published in `packages/blue-data/src/sound-objects/register-sound-object-types.ts` and `packages/blue-data/src/sound-objects/sound-object-registry.ts`; retain existing graph-migration ordering and project-version-independent resource loading.
- [X] T014 [US1] Replace legacy constructors with source-compatible deprecated Machine adapters retaining their distinct names/defaults and canonical serialization in `packages/blue-data/src/sound-objects/sound.ts` and `packages/blue-data/src/sound-objects/object-builder.ts`; update exports and adapter regression tests in `packages/blue-data/src/index.ts` and `packages/blue-data/src/sound-objects/sound.test.ts`.
- [X] T015 [US1] Preserve existing Sound one-note and ObjectBuilder generator/processor/placement behavior through the Machine facade in `packages/blue-data/src/sound-objects/machine.ts`, including sync/async execution and literal control substitution; verify legacy output against the captured baseline in `packages/blue-data/src/sound-objects/object-builder.test.ts`.
- [X] T016 [US1] Exercise the legacy inventory through load, render, canonical save/reload and rerender in `packages/blue-data/src/sound-objects/machine-xml.test.ts`, comparing notes, references, envelopes, UDOs, tables and routing as specified in `specs/119-machine-consolidation/quickstart.md`.

## Phase 4: User Story 2 — Make one sound with one editor (P1)

**Goal**: Create, edit, audition and undo a default Audio Machine through one authoritative editor.

**Independent test**: Add a Machine on a SoundLayer and Track, edit instrument and control, preview/cancel, save/reopen and perform commit→undo→redo; verify all output choices retain inactive content.

### Verification

- [X] T017 [P] [US2] Add typed bridge and history tests in `packages/blue-app/src/shared/score-machine-history.test.ts` for creation, output/timing transitions, source settings, code/command/comment, interface/preset, curves and shared replacement; assert labels, XML, IDs, links, ordering, dirty state, snapshots and runtime reconciliation across commit→undo→redo.
- [X] T018 [P] [US2] Add editor tests in `packages/blue-app/src/renderer/tests/machine-editor.test.tsx` for Audio default, three outputs independently of source/language, retained disabled content, shared controls, distinct locks/comments, automation, presets, keyboard audition, tabs and popouts.
- [X] T019 [P] [US2] Add preview cancellation and failed-edit isolation tests in `packages/blue-app/src/shared/render-freeze-contract.test.ts` and `packages/blue-app/src/main/freeze-score-objects.test.ts`, checking canonical state and transient resource cleanup.

### Implementation

- [X] T020 [US2] Add serializable Machine snapshot/patch variants with explicit source fields, authored timing and derived capabilities in `packages/blue-app/src/shared/project-editor/contract.ts` and `packages/blue-app/src/shared/project-editor/snapshot-score.ts`.
- [X] T021 [US2] Implement validated Machine patches, semantic labels and atomic output/timing transitions through existing ProjectHistory in `packages/blue-app/src/shared/project-editor/patch-score.ts` and `packages/blue-app/src/shared/project-editor/identity.ts`; preserve inactive fields and reject invalid final states before mutation.
- [X] T022 [US2] Build the shared Interface, Score, Instrument, Automation, UDO and Comments views with Audio/Score/Both selector, separate score source/language controls and per-note target help in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx`; reuse existing BSB/code/curve components and keep tab state transient.
- [X] T023 [US2] Register the Machine editor and replace Sound/ObjectBuilder creation, conversion and display dispatch with Machine capabilities in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editor-registry.tsx` and `packages/blue-app/src/shared/project-editor/patch-score.ts`, preserving imported authored names.
- [X] T024 [US2] Route preview, cancellation and runtime reconciliation for Machine edits through the existing document/host lifecycle in `packages/blue-app/src/main/freeze-score-objects.ts` and `packages/blue-app/src/shared/project-editor.ts`; inactive generator and local processors must not execute in Audio.
- [X] T025 [US2] Verify BOTH/SCRIPT with REPEAT and repeat point → AUDIO → save/reload → BOTH, adapter serialization, switch-away/switch-back and history preservation in `packages/blue-app/src/shared/score-machine-history.test.ts` and `packages/blue-data/src/sound-objects/machine-xml.test.ts`.

## Phase 5: User Story 3 — Generate patterns with a private sound (P1)

**Goal**: Generate mixed self and ordinary notes with one private instrument per surviving occurrence and correct Track routing.

**Independent test**: Generate at least three self notes and one ordinary note on a SoundLayer and Track; verify destinations, shared occurrence envelope, Track mixer association and no automatic extra note.

### Verification

- [X] T026 [P] [US3] Test Audio/Score/Both with note-text and all supported script languages, self-only/ordinary-only/mixed/empty output, inactive paths, exact note/resource counts, reserved names and missing self errors in `packages/blue-data/src/sound-objects/machine.test.ts` and `packages/blue-data/src/sound-objects/object-builder-runtime.test.ts`.
- [X] T027 [P] [US3] Test note-text grammar and line diagnostics, supported shorthand/quotes/comments, malformed events and rejection of non-note statements while preserving legacy SCRIPT filtering in `packages/blue-data/src/utilities/score.test.ts`.
- [X] T028 [P] [US3] Test per-note Track assignment, named/fractional/negative ordinary targets, numeric surrogate collisions, sign/fraction changes and explicit processor retargeting in `packages/blue-data/src/sound-objects/track-instrument-override.test.ts` and `packages/blue-data/src/sound-objects/note.test.ts`.
- [X] T029 [P] [US3] Test one shared private resource and parameter set per surviving hybrid group, no allocation after filtering/retargeting, direct outputs/named sends, conflicting UDOs and late tables in `packages/blue-data/src/sound-objects/sound-occurrences.test.ts` and `packages/blue-data/src/blue-data/csd-policy.test.ts`.

### Implementation

- [X] T030 [US3] Implement strict authored note-text parsing and exact `[-]<MACHINE_ID>[.DIGIT+]` p1 recognition, with source/line errors and existing script parsing compatibility in `packages/blue-data/src/utilities/score.ts`.
- [X] T031 [US3] Carry explicit self/ordinary target intent and transient occurrence provenance through note copies and processing in `packages/blue-data/src/sound-objects/note.ts`; preserve binding for sign/fraction edits, clear it on integral destination change and never infer it from numeric equality.
- [X] T032 [US3] Generate one source batch per request in `packages/blue-data/src/sound-objects/machine.ts`: Audio emits only the automatic note; Score runs custom source without private compilation; Both emits only generated self/ordinary notes and allocates private resources on demand.
- [X] T033 [US3] Preserve self targets during Track assignment and ordinary target behavior in `packages/blue-data/src/sound-objects/sound-layer.ts` and `packages/blue-data/src/sound-objects/track-instrument-override.test.ts`.
- [X] T034 [US3] Extend deferred occurrence finalization in `packages/blue-data/src/sound-objects/sound-occurrences.ts` to group surviving self notes after outermost processors, bind one private instrument/parameter/channel set per group, associate its Track and preserve UDO/table/global/always-on lifetimes.

## Phase 6: User Story 4 — Reuse and transform Machine occurrences (P1)

**Goal**: Keep group envelopes and resources independent through Instances, nested transforms, repetitions and range playback.

**Independent test**: Render two overlapping library Instances on different Tracks with at least three repetitions each; compare six independent groups, scaled and partial envelopes, seeks and mixed file-audio playback to full playback.

### Verification

- [X] T035 [P] [US4] Add group transformation tests in `packages/blue-data/src/sound-objects/sound-occurrences.test.ts` for overlapping Instances, classic overlap, short repeat points, nested scale/repeat, leading silence, NONE tails, positive-span errors, partial repeats and range-start/end phase.
- [X] T036 [P] [US4] Add mixed Machine/file/frozen Instance tests in `packages/blue-data/src/sound-objects/instance.test.ts` and `packages/blue-data/src/sound-objects/audio-file.test.ts` for NONE/SCALE/REPEAT, seek, duration and empty nested instances.
- [X] T037 [US4] Add native and Python processor copy/reorder/filter/retarget, sync/async equivalence, deterministic rerender and exactly-once counting-script checks in `packages/blue-data/src/sound-objects/object-builder-runtime.test.ts` and `packages/blue-data/src/sound-objects/sound-occurrences.test.ts`.

### Implementation

- [X] T038 [US4] Transform group descriptors alongside note batches, fork one descriptor per repeated group, preserve full envelope speed when clipping and reject invalid hybrid spans in `packages/blue-data/src/utilities/score.ts` and `packages/blue-data/src/sound-objects/sound-occurrences.ts`.
- [X] T039 [US4] Propagate fresh occurrence identity, transformed placement and range through nested containers and library references in `packages/blue-data/src/sound-objects/instance.ts` and `packages/blue-data/src/sound-objects/poly-object.ts`, preserving file-audio seek semantics.
- [X] T040 [US4] Preserve target and group provenance for surviving/copied notes across host-backed processor boundaries in `packages/blue-data/src/sound-objects/note.ts` and `packages/blue-data/src/utilities/score.ts`; finalize only after the outermost processor.
- [X] T041 [US4] Replace legacy Sound class-name checks with active private-resource capability while retaining Score-only range behavior in `packages/blue-data/src/blue-data/csd-policy.ts` and `packages/blue-data/src/sound-objects/instance.ts`.

## Phase 7: User Story 5 — Execute and reuse Machines across hosts (P2)

**Goal**: Use canonical Machines across library, preview, freeze, desktop and CLI paths while enforcing Live eligibility and failure isolation.

**Independent test**: Transfer, preview, freeze/restore and compile representative Machines in desktop and built CLI, including Java-backed execution; trigger Score in Live and reject private-instrument Live edits atomically.

### Verification

- [X] T042 [P] [US5] Test active-path runtime detection, sync runtime-required errors, Java/external bindings and failures, inactive runtime independence and preserved output files in `packages/blue-data/src/blue-data/runtime-policy.test.ts` and `packages/blue-cli/src/cli-host.test.ts` and `packages/blue-cli/src/java-runtime.test.ts`.
- [X] T043 [P] [US5] Test canonical library/clipboard/BlueShare transfer, freeze/restore, export rejection for Java-required destinations and failure isolation in `packages/blue-app/src/main/unified-library/library-transfer-service.test.ts` and `packages/blue-app/src/main/unified-library/export-compatibility.test.ts`.
- [X] T044 [P] [US5] Test Score Live trigger and rejection of Audio/Both through insertion, mode changes, nested/shared references and library replacement without changing history or bindings in `packages/blue-data/src/live/blue-live-trigger.test.ts` and `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.test.ts`.
- [X] T045 [P] [US5] Add built CLI/Csound acceptance and portable host-path cases using `path.join`/`os.tmpdir`, synthetic Windows paths and injected host errors in `packages/blue-cli/src/cli-smoke.test.ts`; retain existing output on runtime failure.

### Implementation

- [X] T046 [US5] Update active source/processor runtime and CSD capability detection in `packages/blue-data/src/blue-data/runtime-policy.ts` and `packages/blue-data/src/blue-data/csd-policy.ts`; retain host-owned Java, external execution and engine boundaries.
- [X] T047 [US5] Route Machine classification, canonical resource transfer, clipboard and explicit incompatible export diagnostics through `packages/blue-data/src/libraries/library-payload-adapters.ts`, `packages/blue-app/src/shared/unified-library.ts` and `packages/blue-app/src/main/unified-library/import-export-service.ts`; make `packages/blue-app/src/main/unified-library/project-adapter.ts` count and safely handle Track, Pattern, frozen, Live and library references during usage previews and deletion, with history/identity coverage in `packages/blue-app/src/main/unified-library/project-item-editing.test.ts`.
- [X] T048 [US5] Integrate canonical Machine resources with preview and frozen original restore in `packages/blue-app/src/main/freeze-score-objects.ts` and `packages/blue-data/src/utilities/freeze-render-data.ts`, isolating temporary resources and repairing references through the document bridge.
- [X] T049 [US5] Enforce Score-only Live eligibility across insertion and mutation, including dependent shared references, before commit in `packages/blue-data/src/live/blue-live-trigger.ts` and `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts`.
- [X] T050 [US5] Align desktop and CLI preparation, active runtime selection and recoverable errors using existing hosts in `packages/blue-app/src/main/java-runtime/java-runtime-client.ts`, `packages/blue-cli/src/cli.ts` and `packages/blue-cli/src/java-runtime.ts`; preserve native filesystem paths and prior output on failure.

## Phase 8: Polish and cross-cutting validation

- [X] T051 Remove superseded production Sound/ObjectBuilder editor and class-name dispatch only after replacement coverage passes, retaining public adapters and input aliases in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editor-registry.tsx` and `packages/blue-data/src/sound-objects/sound-object-registry.ts`.
- [X] T052 Run the full manual and automated acceptance matrix, including editor/popout, all output transitions, legacy inventory, six occurrence groups, host failures and Java/Csound checks, recording outcomes and scoped exceptions in `specs/119-machine-consolidation/quickstart.md`.
- [X] T053 Run affected data, app and CLI tests/builds, `pnpm --filter @blue/app build:main`, `build:preload`, `typecheck:renderer`, built CLI/Csound checks, `pnpm test`, `pnpm lint` and `git diff --check` from the root as specified in `specs/119-machine-consolidation/quickstart.md`.
- [X] T054 Run path-sensitive host checks on native Windows and supported macOS/Linux runners; record results or a scoped outstanding environment limitation in `specs/119-machine-consolidation/quickstart.md`.

## Dependencies and execution order

- Setup → foundational preservation/model → US1. T003/T004 gate activation of T013; legacy conversion and baseline playback establish the first deliverable.
- US2 builds on US1's canonical model and generation. US3 builds on US1 and the output/document contract from US2. US4 builds on US3's target provenance and occurrence finalizer. US5 integrates the completed generation and editor paths; its independent verification fixtures can be prepared after the foundation.
- Final validation follows all stories. Tests precede the implementation they verify when practical; tasks touching the same file execute serially even when their story is otherwise independent.

```text
Setup → Foundation → US1 → US2 → US3 → US4 → US5 → Polish
```

## Parallel examples

- **US1**: After foundation, T008, T009, T010 and T011 cover separate contract and acceptance seams; coordinate edits if a test file overlaps later implementation.
- **US2**: T017, T018 and T019 can establish bridge, UI and preview regressions independently before their implementations.
- **US3**: T026–T029 cover generation, parser, targeting and finalization in separate test seams; run T032–T034 in dependency order.
- **US4**: T035 and T036 cover occurrence transforms and file playback independently; T037 shares occurrence tests with T035 and must be coordinated rather than edited simultaneously.
- **US5**: T042–T045 cover runtime, transfer, Live and built-CLI boundaries in separate test files.

## Implementation strategy

1. Complete setup and BSB preservation, then deliver US1 as the migration MVP and validate legacy projects independently.
2. Add the one-editor Audio workflow (US2), then hybrid targets and group finalization (US3), followed by nested occurrence transformations (US4).
3. Complete host/resource and Live integration (US5), retire duplicate dispatch, and run the cross-package acceptance matrix. Preserve existing opt-in performance measurement procedures; ordinary correctness results are not performance acceptance.

## Phase 9: Convergence

- [X] T055 Fix Machine editor audition ownership and close/cancel cleanup in `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx` and the existing playback lifecycle: release auditions started by timeline and Instance editors as well as library drafts, handle closure during a pending audition start, and avoid stopping an unrelated audition. Add focused close/cancel and pending-start regressions in `packages/blue-app/src/renderer/tests/machine-editor.test.tsx`, asserting preview cleanup and unchanged committed project content per US2/AC3 and FR-017 (partial).
- [X] T056 Report the private-instrument placement reason for every rejected Live Space clipboard/cell insertion in `packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx` and `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` instead of silently returning null/false. Cover direct Audio/Both Machines and nested/shared-reference candidates, preserving the existing cell, selection, history and runtime bindings on rejection, with renderer and document-boundary regressions per US5/AC4 and FR-019 (partial).
- [X] T057 Hide or disable inactive Machine-local time-behavior, repeat-point and note-processor controls in Audio output through `packages/blue-app/src/shared/project-editor/snapshot-score.ts` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx`. Preserve authored settings for switching back, keep outer Instance placement controls active, and add inspector tests for output transitions and history restoration per plan: Editor and history slice / referenced editor-and-history contract and T022 (partial).
- [X] T058 Complete the remaining desktop acceptance from T052 on a running Blue application: create and audition Audio Machines on SoundLayers and Tracks, exercise all output transitions, editor/popout ownership, preview close/cancel, freeze/restore, and representative hybrid routing/envelope playback. Record actual outcomes and any scoped exceptions in `specs/119-machine-consolidation/quickstart.md`; retain the separately documented native Windows/Linux validation limitations without treating synthetic path tests as native acceptance per T052, SC-002 and SC-008 (partial).


## Phase 10: Editor presentation refinement

- [X] T059 Show only mode-relevant Machine tabs, retain hidden content, and fall back to Interface when a selected tab becomes unavailable. Remove inactive-content banners, place the shared Edit code setting in Score/Instrument/UDO toolbars, and move score-target guidance into contextual info-icon help with host-document dialog behavior. Cover mode changes, retained values, history patch routing, popup focus/dismissal/isolation and popout hosting in `packages/blue-app/src/renderer/tests/machine-editor.test.tsx`.


## Phase 11: Compact history audit

- [X] T060 Verify Machine edits against develop's compact history contract. Route interface/preset edits through owner-only BSB preparation using the existing Machine validator; short-circuit selection-only patches; extend the 32-action matrix to canonical Machines and cover bounded records with large unrelated content, long program span edits, grouped control updates/cancellation and shared identity restoration.

## Phase 12: Review follow-up

- [X] T061 Restore Score completions and handle accepted Live Space paste selection, including nested references and consistent rejection guidance.
- [X] T062 Verify reserved-name rejection is atomic for project history and library drafts after rename and nested paste.
- [X] T063 Refine the output selector, tab restoration, code toolbars, locked UDO workspace, and conversion confirmation.
- [X] T064 Group Machine comment and command edits and use a host-window dialog for automation parameter selection.
- [X] T065 Run focused regressions, desktop interaction checks, and workspace validation for the review follow-up.
