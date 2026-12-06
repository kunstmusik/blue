# Tasks — Library and grid transfers

**Spec 128** · **Branch** `codex/clip-launcher` · [Specification](spec.md) · [Implementation plan](plan.md) · [Transfer contracts](contracts/transfers.md)

Tasks track implementation and verification. Paths are relative to the worktree root. `[P]` marks work that can run alongside another task in the same phase when its stated prerequisites are available. The proposed renderer files are `clips/clip-transfers.ts`, its unit test and `browser/clips-transfers.browser.test.tsx`.

## Phase 1 — Setup

- [X] T001 [P] Extend the existing fixture in `packages/blue-app/src/main/clips-history-test-support.ts` for two root groups with same-named Tracks, two scenes, a shared definition, a Stop and a synced AudioClip. Preserve the existing fixture defaults for its callers.
- [X] T002 [P] Add the transfer-focused fixture in `packages/blue-app/src/renderer/browser/clips-transfers.browser.test.tsx`, reusing the real secondary-document setup from `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`. Expose history and transport call counts for cancellation assertions.

## Phase 2 — Shared prerequisites

- [X] T003 [P] Define the revision-bound bin target and strict `clipsBin` Library target extension in `packages/blue-app/src/shared/unified-library.ts` using the existing `TrackRef` and `ClipCellExpected` shapes from `packages/blue-app/src/shared/project-editor/contract.ts`. Cover malformed kinds, IDs, revisions and member combinations in `packages/blue-app/src/shared/unified-library.test.ts`.
- [X] T004 [P] Add transfer family classification and host-owned hover/claim/cancel state in `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-transfers.ts`. Recognize Library, internal authoring, native audio and File Manager types, including protected dragover. Keep document objects, raw XML and file contents out of native descriptors.
- [X] T005 Verify one winning drop, duplicate claim, clearing before versus after claim, mixed payload rejection, closed host, Escape and project replacement in `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-transfers.test.ts`. A window focus change during a valid native drag must allow handoff.
- [X] T006 Route bin drop feedback and dispatch through a single owner in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-commands.ts`. Capture both project context and observed cell, maintain the current audio-file import handler, and expose the verb, destination, displaced occupant and rejection reason to pointer and keyboard users.

## Phase 3 — US1 Bring a Library SoundObject into a bin (P1, MVP)

**Independent acceptance.** Two user copies, two links and one explicit independent project variation reopen correctly. Only the two links follow a musical edit to the plain project definition.

- [X] T007 [P] [US1] Add service cases for automatic source defaults, explicit independent copy, same-named sources, wrong types, obsolete source revisions, unresolved dependencies and replayed tokens in `packages/blue-app/src/main/unified-library/library-transfer-service.test.ts`. Assert existing Score and Blue Live destinations retain their policies.
- [X] T008 [P] [US1] Add direct structural-history coverage in `packages/blue-app/src/main/unified-library/project-transfer.test.ts` and `packages/blue-app/src/main/unified-library/project-item-editing.test.ts`. Exercise independent content, exact selected definition, per-wrapper state, definition use count/edit/delete, Undo/Redo, displaced Stop and saved/dirty state. Verify the first linked bin, removal/restoration of the last use, and reference equality with the canonical definition on commit, Undo, Redo and reopen.
- [X] T009 [P] [US1] Cover last explicit copy/cut provenance and late/failed hydration in `packages/blue-app/src/renderer/tests/score-clipboard.test.ts` and `packages/blue-app/src/renderer/tests/library-store.test.ts`. Include a Score Instance which also populates the Library clipboard, a second Library copy, an incompatible latest source and a removed definition.
- [X] T010 [US1] Implement authoritative `clipsBin` validation and source-dependent mode resolution for Library preview/apply in `packages/blue-app/src/main/unified-library/service.ts` and check the existing boundary in `packages/blue-app/src/main/unified-library/ipc.ts`. Preserve the claimed drag across dragend, consume the token once and revalidate scope, current source and target on apply.
- [X] T011 [US1] Materialize the single One-shot at local zero in `packages/blue-app/src/main/unified-library/project-adapter.ts`, using `packages/blue-data/src/clips/clip-copy.ts` and `packages/blue-data/src/libraries/library-transfer.ts`. Resolve the exact project member on the private candidate, validate nested references and dependencies, scope the structural graph to `clips` and `sObjLib` to preserve reference identity, change only Clips content and publish one named action with correct runtime reconciliation.
- [X] T012 [US1] Record explicit copy generations in `packages/blue-app/src/renderer/stores/library-store.ts` and `packages/blue-app/src/renderer/stores/score-selection-store.ts`. Carry the initiating generation through Score hydration in `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx` and other existing SoundObject copy paths. Preserve the ordinary Score/Clips clipboard payload, including Instance wrapper and clip mode.
- [X] T013 [US1] Wire Library drop, focused Cmd/Ctrl+V, context Paste and **Paste Independent Copy** in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-clipboard.ts`. Send the existing drag or clipboard reference to main, preserve defaults in other Library destinations and announce the selected operation before application.
- [X] T014 [US1] Verify both Library source surfaces, paste ordering, immediate replacement, detached-to-docked gestures, stale completion and focus in `packages/blue-app/src/renderer/browser/clips-transfers.browser.test.tsx`. A drag must preserve previous clipboard contents and valid default placement must require no mode question.

## Phase 4 — US2 Rearrange clips and scenes (P2)

**Independent acceptance.** Move across same-named Tracks onto a Stop, copy to a third address and reorder rows. Undo each action once. A running move retires only the affected old addresses.

- [X] T015 [P] [US2] Write move/copy contract and history cases in `packages/blue-app/src/main/clips-copy-history.test.ts` for same cell, same Track/different scene, same scene/different Track, distinct groups, replacing Stop/clip, fresh IDs, intentional links, synced audio and stale source/destination. Assert both cells and dirty state on commit→undo→redo.
- [X] T016 [P] [US2] Extend `packages/blue-app/src/main/clip-playback.test.ts` for moved, queued and displaced clip origins, retained sounding copies and scene reorder. Assert Undo/Redo cannot re-trigger a source or retarget a voice and unrelated Tracks stay active.
- [X] T017 [US2] Add the discriminated `transferClip` operation, strict decoder and semantic labels in `packages/blue-app/src/shared/project-editor/contract.ts` and `packages/blue-app/src/shared/project-editor/patch-clips.ts`. Require both exact addresses, observed source clip and destination state. Accept a new ID only for Copy.
- [X] T018 [US2] Implement atomic application in `packages/blue-app/src/shared/project-editor/patch-clips.ts` using the private Clips candidate prepared in `packages/blue-app/src/main/project-history-bsb.ts`. Validate both ends before any write, return unchanged for the same cell, clear then set for Move and use existing duplication helpers for Copy. Verify publication reaches the existing address-based playback reconciliation.
- [X] T019 [US2] Add internal bin and scene drag sources and claim handling in `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-transfers.ts` and `packages/blue-app/src/renderer/components/workbench/panels/clips/ClipBin.tsx`. Use the bin body, protect its launch control, cancel pending Stop toggles, suppress post-drag clicks and derive Copy from the platform modifier at drop.
- [X] T020 [US2] Integrate **Move to bin** and **Copy to bin** and their pointer equivalents in `packages/blue-app/src/renderer/components/workbench/panels/clips/ClipDestinationDialog.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`. Show target scene, group, Track and observed occupant. Focus the committed destination from the fresh snapshot and invalidate a stale source editor.
- [X] T021 [US2] Add before-row and end-of-list reorder targets to `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx`, calling the existing `moveScene` operation used by Move up/down. Keep row focus, source IDs, Stop markers and playing-scene attribution.
- [X] T022 [US2] Exercise real host documents, named commands, modifiers, no-op moves, cancelled drag versus click/double-click and reorder endpoints in `packages/blue-app/src/renderer/browser/clips-transfers.browser.test.tsx`. Verify pre-existing bin navigation and launch/stop controls in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx`.

## Phase 5 — US3 Copy a Score item into a scene (P2)

**Independent acceptance.** Bring a linked Score Instance and a synced AudioClip into Clips through **Copy** and **Paste** and through **Copy to Clips…**. Paste can choose another eligible Track. The direct command keeps the owning Track. The originals, intentional references and media identity survive undo, redo and Save As.

- [X] T023 [P] [US3] Cover an identity-checked Score Instance and synced AudioClip, exact-Track admission, obsolete item, duplicate names and media relocation in `packages/blue-app/src/main/clips-copy-history.test.ts`. Include a relative path and a synthetic Windows path under normal project/Clips media base rules.
- [X] T024 [P] [US3] Verify that `packages/blue-app/src/renderer/tests/track-layer-group-canvas.test.tsx` covers the existing Score pointer edits and **Copy to Clips…** selection requirements. Cover one root Track item, multi-selection rejection, normal move, trim, AudioClip slip and fade, and cancellation without a Score edit.
- [X] T025 [US3] Use the shared Score **Copy** action and the existing **Copy to Clips…** command in `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx`. Capture the exact `TrackItemRef` for the direct command and keep the ordinary Score pointer lifecycle.
- [X] T026 [US3] Resolve **Paste** from the shared Score clipboard in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` through `pasteClip` at any eligible bin. Reuse `copyScore` in `packages/blue-app/src/shared/project-editor/patch-clips.ts` for **Copy to Clips…**, binding it to the owning group, Track and captured revision. Preserve the clipboard and Score selection on the direct route.
- [X] T027 [US3] Compare Score **Copy** and bin **Paste** with **Copy to Clips…** from a detached Score in `packages/blue-app/src/renderer/browser/clips-transfers.browser.test.tsx`. Verify cross-Track Paste, precise same-Track routing for the direct command when names repeat, stale target rejection and cancellation.

## Phase 6 — US4 Place a clip or scene at a pointed Score beat (P3)

**Independent acceptance.** At bar five a one-bar Loop, a four-bar phrase and a short One-shot preview six items on their owning Tracks. Keyboard and drag results agree, and one conflict blocks all six.

- [X] T028 [P] [US4] Cover the explicit anchor, wrong Track, repeated confirmation, mixed beat/second durations, partial tails, touching boundaries and atomic collision in `packages/blue-app/src/main/clips-placement-history.test.ts` and `packages/blue-data/src/clips/scene-placement.test.ts`. Reuse existing cases where they already assert the outcome.
- [X] T029 [P] [US4] Add snap-on/snap-off, scroll/zoom and hovered-row validation tests in `packages/blue-app/src/renderer/tests/track-layer-group-canvas.test.tsx`. Check the source Track for single-bin drops and exact multi-group Track destinations for scenes.
- [X] T030 [US4] Route bin/scene drop on a root Track through `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx`, sharing the internal descriptor/claim with `packages/blue-app/src/renderer/components/workbench/panels/clips/clip-transfers.ts`. Capture the existing local Score drop beat including snap, clamp and scroll, and open the preview in the receiving host.
- [X] T031 [US4] Extend `packages/blue-app/src/renderer/components/workbench/panels/clips/ScenePlacementDialog.tsx` with an optional captured drop anchor and an editable finite nonnegative start beat. Preserve the menu’s playhead default, invalidate the proposal on beat/span edits, bind refresh to the same source, and commit only the displayed revision via the existing placement bridge.
- [X] T032 [US4] Integrate cancel, focus restoration, closed source or target host and competing drag cleanup in `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/clips/ScenePlacementDialog.tsx`. Ensure late dragend cannot cancel a claimed preview and a project switch invalidates it.
- [X] T033 [US4] Compare pointer and keyboard placements, advancing playhead, externally changed project, repeated confirmation and destination focus in `packages/blue-app/src/renderer/browser/clips-transfers.browser.test.tsx`. Assert the same six items, one history entry and an untouched transport.

## Phase 7 — Integration and handoff

- [X] T034 [P] Update `docs/manual/clips.qmd` and `docs/manual/soundobject-library.qmd` with the source defaults, explicit independent command, platform copy modifiers, keyboard alternatives, Track routing and pointed-beat placement.
- [X] T035 [P] Verify protected/malformed and conflicting drag payloads, available single-file OS and File Manager audio routes, old projects with no Tracks and Blue Live routing in `packages/blue-app/src/renderer/browser/clips-panel.browser.test.tsx` and `packages/blue-app/src/main/unified-library/project-transfer.test.ts`. Confirm authoring a storable but unlaunchable source works with the engine stopped.
- [X] T036 Run the focused suites, affected builds, workspace tests, lint and whitespace checks in `specs/128-library-grid-transfers/quickstart.md`. Record actual results, including reference and media round-trip evidence and any unavailable environment.
- [ ] T037 Perform the native docked↔detached pointer and keyboard scenarios in `specs/128-library-grid-transfers/quickstart.md` on macOS, Windows and Linux. Record OS and commit per result, then mark the implemented scope and acceptance evidence in `specs/128-library-grid-transfers/spec.md`.

## Dependencies and parallel execution

- Setup T001 and T002 can run together. T003 and T004 can run together. T005 and T006 consume the classifier, and story integrations use its single drop owner.
- US1 is the independently deliverable MVP after the foundation. Run T007, T008 and T009 concurrently. Main T010–T011 and renderer T012 can progress independently before T013–T014.
- US2 can start after the foundation. Run T015 alongside T016. Join the patch and renderer work before T022. US3 can prepare T023 alongside T024. US4 can prepare T028 alongside T029.
- US3 reuses Score clipboard state from T012, bin Paste from T013 and the existing direct copy command. US4 reuses the bin and scene drag sources from US2. Complete source registration in T019 before integrating T030. Each story has its own acceptance fixture and keyboard commands.
- Schedule shared edits in `ClipsPanel.tsx`, `TrackLayerGroupCanvas.tsx`, `clip-transfers.ts` and the transfer browser suite sequentially. Coordinate shared main test files before integrating US3 and US4. T034 and T035 can run together, followed by T036 and T037.

## Acceptance coverage

| Requirements | Story and tasks | Observable result |
| --- | --- | --- |
| FR-001–004 | US1, T007–T014 | SC-001 and SC-005. Default semantics, explicit variation, correct clipboard and persisted references. |
| FR-005–008 | US2, T015–T022 | SC-002. One atomic move/copy, occupied targets, scene order and playback origin. |
| FR-009 | US3, T023–T027, T042 | SC-003. Paste can choose any eligible bin. The direct command retains the owning Track. Both preserve the Score source and media identity. |
| FR-010–011 | US4, T028–T033 | SC-004. Captured beat, exact placements, conflict rejection and atomic commit. |
| FR-012–014 | T003–T006, T008, T014–T016, T022–T024, T027–T037 | SC-001–005. Undo/redo, compatibility, accessible docked/detached operation and safe cancellation across all workflows. |

**Delivery order.** Ship or review US1 first. Grid work adds routing and reordering. Score import and placement add the two interchange directions. Each increment must pass its own acceptance checks before the final platform runs.

## Phase 8: Convergence

- [X] T038 CRITICAL Repair the TypeScript-incompatible runtime reconciliation fixture in `project-item-editing.test.ts` and run the clean host-test project used by PR CI so native acceptance can execute, per Constitution V and T036 (contradicts).
- [X] T039 Open the Library tree's keyboard context menu using the focused row's own document and window. Verify both User Libraries and Project SoundObjects can Copy in a real secondary document and Paste into docked Clips, per FR-004, FR-013 and SC-005 (partial).
- [X] T040 Report the actual Clips operation at the Library source, including independent copies, links, rejected drops and cancellation. Clear obsolete transfer feedback when its interaction or destination is superseded, per FR-001, FR-006 and FR-013 (contradicts).
- [X] T041 Validate Library drag descriptors against the existing strict contract and the recorded source ID, type and scope before claim. Cover mismatched and malformed payloads with zero mutation or clipboard change, per T004, T005, T035 and the transfer contract (partial).

## Phase 9 — Score transfer design revision

- [X] T042 Apply the 2026-12-06 decision for US3 across the specification, plan, contracts, manual and implementation. Score items enter Clips through the shared Copy/Paste clipboard or the existing **Copy to Clips…** menu command. Remove the Score transfer handle and outbound Score native-drag path. Verify both commands with a linked Instance and a synced AudioClip, preserve normal Score editing and verify native clip/scene drops onto Score still preview the pointed beat. Update desktop acceptance to exercise the revised workflows.

## Phase 10: Convergence

- [X] T043 Correct Library drag-end feedback when a Clips bin was hovered but the operating system reports a copy or move without a destination drop. Report completed project changes from their acknowledged result. Cover an unclaimed end, a confirmed link or independent copy, and zero history entries for the unclaimed end, per FR-013 and T040 (partial).
