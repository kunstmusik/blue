# Tasks: Dynamic mixer routing

**Target** Blue 3.0.0 · **Branch** `codex/clip-launcher` · [Spec](spec.md) · [Plan](plan.md)

Read the [research](research.md), [model](data-model.md), [editing](contracts/editing.md), [engine](contracts/engine.md), [parity](contracts/parity.md) and [validation](quickstart.md) contracts. All paths are worktree-relative. Create named modules or test files where absent. Keep proof with the owning task. A parallel marker allows work in the indicated group after its prerequisites. Run the matching verification before and after each implementation slice.

> Completed tasks and their evidence retain their original scope. The 10 ms transition policy supersedes any earlier assumption of a separate retiring return. The lifecycle tasks below use the current [engine](contracts/engine.md) and [parity](contracts/parity.md) contracts.

## Phase 1 · Setup

- [X] T001 Check `AGENTS.md`, `packages/blue-app/AGENTS.md`, `packages/blue-data/AGENTS.md`, `.specify/memory/constitution.md`, `docs/modularization.md`, `LICENSING.md`, affected licenses, package metadata, notices and headers. Record baseline commit, scope, provenance and current failures in `specs/132-dynamic-mixer-routing/quickstart.md`.
- [X] T002 [P] Reproduce pending Room and Send changes on the staged engine in `packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts`. Preserve the existing fixed-route expectation on incapable peers. Capture startup renders, current versions, capability and layout including actual Csound 7 capabilities.
- [X] T003 [P] Create deterministic dry, two-return, named-writer and delayed-tail fixtures in `packages/blue-data/src/blue-data/live-routing-test-fixtures.ts` with Orchestra and Track sources, independently audible contributions, cancellation-sensitive sums, fresh IDs and a copy with no startup effects or Sends.
- [X] T004 [P] Verify the existing CI baseline in `.github/actions/setup-stock-csound/action.yml`, `.github/actions/setup-blue-build/action.yml`, `.github/workflows/audio-clip-correctness.yml` and `.github/workflows/pr.yml`. Check loaded CLI, SDK, plugins, sidecar and runtime at the native test and packaged smoke boundaries, including `packages/blue-app/scripts/verify-live-orchestra.mjs`. Keep the checksum-pinned 7.0 CI build for required Orchestra tests and preserve notices. Check fallback against a peer missing the feature, independent of minor version. Fail required jobs explicitly when qualified support is missing. Do not widen the native runtime guard to obtain a pass.

## Phase 2 · Foundational prerequisites

Complete setup before these groups. Use the negotiated path when the host and session support it.

- [X] T005 [P] Compare Java Mixer, MixerNode, Channel and Send at the research revision with `packages/blue-data/src/mixer/send.ts` and `packages/blue-data/src/mixer/mixer.ts`. Add `packages/blue-data/src/mixer/live-routing-compatibility.test.ts` for Master aliases, historical defaults, current XML and Disk output, independent effects and Library/BlueShare round trips, disabled mixer, unavailable dependencies, invalid inputs and atomic failure. Confirm no loader or migration change.
- [X] T006 [P] Write `packages/blue-data/src/mixer/live-routing-plan.test.ts` covering exact display/target resolution, reserved names, normalized alias collisions, distinct taps, out-of-order returns, immutable copies, hidden cycles and full proposed state checks against the model.
- [X] T007 [P] Write paired golden, unsupported and malformed wire cases in `packages/blue-engine-client/tests/mixer-routing-protocol.test.ts` and `native/blue-engine/tests/cpp/test_mixer_routing_protocol.cpp`. Cover the six commands, all outcomes, prior feature bytes, bad count products, invalid IDs, nonfinite values, stale owners and truncated/trailing data. Register in `native/blue-engine/tests/cpp/CMakeLists.txt`.
- [X] T008 [P] Add admission, cancellation, duplicate, loss, exhaustion, rollback and session-end tests in `native/blue-engine/tests/cpp/test_live_mixer_revision.cpp`. Record immutable base and exact confirmation frame. Assert no partial plan can mutate the sounding mixer.
- [X] T009 [P] Write `packages/blue-app/src/main/live-routing-history.test.ts` covering typed proposal, mixed batch and bypassed UI rejection, semantic labels, no-op, commit → undo → redo, canonical IDs, references, clean/dirty status and pending recovery. Cover failed paste and unrelated edits to a legacy mix.
- [X] T010 [P] Test stable effect call sites, new Sends, route history, same-frame changes, exact end and deliberate mismatches in `packages/blue-data/src/blue-data/csd-performed-mixer.test.ts`. Preserve direct-render goldens. Verify actual stock execution on each selected build using capability checks. Keep the stock 7.0 baseline and verify the negotiated Orchestra capabilities.
- [X] T011 Implement the pure detached route graph and proposal validator in `packages/blue-data/src/mixer/live-routing-plan.ts` beside `packages/blue-data/src/mixer/mute-solo-policy.ts`. “One Master, unique nonempty subchannel names distinct from Master, outputs and Sends target Master or a subchannel, no self-edge or cycle including disabled Sends.” Include zero taps, distinguish IDs and labels, preserve valid spaces, canonical reverse DFS and legacy behavior. Export documented supported types in `packages/blue-data/src/index.ts`.
- [X] T012 Validate whole isolated Mixer candidates in `packages/blue-app/src/main/project-history-bsb.ts` before delta capture and new values in `packages/blue-app/src/shared/project-editor/patch-document.ts`. Use the same pure rules in `packages/blue-app/src/shared/mixer-routing-validation.ts`. Verify main-side batch rejection and no side effects via `packages/blue-app/src/renderer/tests/mixer-routing-validation.test.ts` and the T009 history tests. Permit unchanged unrelated legacy issues and corrective edits. Reject malformed or newly invalid changes before publication.
- [X] T013 [P] Implement `packages/blue-engine-client/src/mixer-routing-protocol.ts`, capabilities in `packages/blue-engine-client/src/capabilities.ts`, typed operations in `packages/blue-engine-client/src/engine-client.ts` and exports in `packages/blue-engine-client/src/index.ts`. Use the engine contract, checked binary fields, response correlation and version-specific fallbacks.
- [X] T014 [P] Implement matching bounded parsing and serialization in `native/blue-engine/src/protocol/MixerRoutingProtocol.h`, `native/blue-engine/src/protocol/MixerRoutingProtocol.cpp` and identifiers in `native/blue-engine/src/protocol/Protocol.h`. Register sources in `native/blue-engine/CMakeLists.txt`. Preserve existing status bits and reject unknown bytes before mutation.
- [X] T015 [P] Extend `packages/blue-data/src/blue-data/csd-performed-mixer.ts` and `packages/blue-data/src/blue-data/shared-playback-reference.ts` to derive ordered whole-mix intervals from independently authored accepted actions. Preserve one call site per processor incarnation, control clock, original event order and equal-length bounds. Wire the separate performed path in `packages/blue-data/src/blue-data/csd-mixer-codegen.ts`. Exclude native planning data.
- [X] T016 Add prepared schedules, checked storage products, stable slots and reclamation to `native/blue-engine/src/engine/MixerRoutingPlan.cpp` and `native/blue-engine/src/engine/MixerRevisionPublication.cpp`. “At most 256 strip slots including Master, reserved sources and drains, 512 sites, 1024 effects, 1024 Sends and 2048 entries, further limited by negotiated capacity.” Enforce the existing cold, port and receipt ceilings. Include resident, pending and draining resources. Register the new source in `native/blue-engine/CMakeLists.txt`.
- [X] T017 Bind negotiated routing to the existing publisher in `native/blue-engine/src/ipc/ZmqHandler.cpp`, `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/src/protocol/Capabilities.cpp`. “Never reuse request IDs in a generation. Apply only against the confirmed base.” Require manifest and readiness. Verify old-client and old-engine negotiation in `native/blue-engine/tests/cpp/test_engine_capabilities.cpp`.
- [X] T018 Probe performance-time site selection, named ingress, reverse return order, separate meter history, unchanged stateful effects and cancellation-sensitive addition in `native/blue-engine/tests/cpp/test_live_mixer_audio.cpp` with a test fixture in `packages/blue-data/src/blue-data/live-routing-test-fixtures.ts`. Compare direct stock audio and check bounded operations without timing assertions. Record the result in `specs/132-dynamic-mixer-routing/research.md` before integration.

## Phase 3 · US1 · Build a reverb return (P1, MVP)

**Goal** Add Room, ReverbSC and two chosen Post Sends mid-loop. Support both lifetimes, history, instrument Apply and handoff without a restart.

**Independent test** Start with no returns. Follow listening check 1 in [quickstart](quickstart.md#four-independent-listening-checks). Require exactly one dry path, both separate wet contributions and uninterrupted releases. Reverse the steps through empty Room. Verify FR-001, FR-002 and FR-005 through FR-011.

### Verification

- [X] T019 [P] [US1] Reproduce the pending route and temporary unity Master problem in `packages/blue-app/src/renderer/browser/live-routing.browser.test.tsx`. Cover direct target choice, cancel, both window hosts, keyboard Add, stale Library drop and amount preview cancellation.
- [X] T020 [P] [US1] Add `packages/blue-app/src/main/live-routing-workflow.integration.test.ts` for the running empty mixer, rapid dependent Add/insert/Send, held notes, coincident Apply, launch, wrap and Return in both modes. Compare the legacy pending path, session shutdown and unexpected peer decline.
- [X] T021 [P] [US1] Add `packages/blue-app/src/main/live-routing-parity.integration.test.ts` to compare Room through an explicit final silent suffix using the independent reference. Reject a temporary Master Send, missing first wet block, lost effect state, wrong tap and late action.
- [X] T022 [P] [US1] Cover same-block compatible ingress, rejected conflicting source changes and unperformed boundaries in `native/blue-engine/tests/cpp/test_live_mixer_coincident_audio.cpp` and `native/blue-engine/tests/cpp/test_orchestra_revision.cpp`.
- [X] T023 [P] [US1] Test Main adoption and recovery in `packages/blue-app/src/main/live-mixer-reconciliation.test.ts`. Simulate cancellation, out-of-order receipts, stale generation, unsupported effects, pending dependencies, controls during preparation and lost acknowledgement. Assert independent edits remain available.

### Implementation

- [X] T024 [US1] Capture exact named ingress dependencies including generated substitutions in `packages/blue-data/src/arrangement.ts` and `packages/blue-data/src/mixer/mixer.ts`. Build the versioned stable slot, control, layout and meter manifest including empty chains and reserved source ingress in `packages/blue-data/src/mixer/live-mixer-plan.ts`.
- [X] T025 [US1] Implement bounded seed/read/add and performance-time schedule access in `native/blue-engine/src/csound/LiveMixerHost.cpp` and `native/blue-engine/src/csound/LiveMixerHost.h`. Keep per-lane state, cold racks and existing init-rate APIs. Document and enforce separate multiply/add rounding in `native/blue-engine/CMakeLists.txt`. No callback allocation or per-route recompilation.
- [X] T026 [US1] Emit the optional scheduled BlueMixer path in `packages/blue-data/src/blue-data/csd-live-routing.ts` and connect `packages/blue-data/src/blue-data/csd-mixer-codegen.ts`. Seed ingress, preserve source order, Pre/level/Post/pan/gates and meter timing, run returns then Master once, clear once and preserve original Disk output.
- [X] T027 [US1] Claim and complete one routing revision in `native/blue-engine/src/engine/CsoundEngine.cpp` and `native/blue-engine/src/engine/MixerRevisionPublication.cpp`. Distinguish proven compatible ingress from topology revision in `native/blue-engine/src/engine/RuntimeScoreSession.cpp` and `native/blue-engine/src/engine/OrchestraRevisionPublication.cpp`. Preserve true stale guards, mixer then Orchestra order and existing due-note behavior.
- [X] T028 [US1] Project full authored and confirmed endpoints in `packages/blue-app/src/main/live-mixer-project.ts`. Classify output, name, Send and site changes alongside controls and history replay in `packages/blue-app/src/main/project-runtime-reconciliation.ts`, `packages/blue-app/src/main/project-history-runtime-patches.ts` and `packages/blue-app/src/main/live-mixer-commit.ts`. Include empty buses in equality and fingerprints.
- [X] T029 [US1] Extend `packages/blue-app/src/main/live-mixer-reconciliation.ts` with a focused `packages/blue-app/src/main/live-routing-reconciliation.ts` using the same queue. Compose dependent gestures on current confirmed owners. Inspect uncertain writes, rebase, retry freed capacity, undo additions, release claims and keep pending feedback scoped to unresolved groups.
- [X] T030 [US1] Wire negotiated routing in `packages/blue-app/src/main/engine-bridge.ts` and `packages/blue-app/src/main/main.ts`. Use confirmed route projections in `packages/blue-app/src/main/shared-project-playback.ts` and `packages/blue-data/src/score/runtime-score.ts`. Prevent independent Score edits, reader admission or Apply from reviving startup routes or compiling draft sources. Preserve legacy playback when routing is unavailable.
- [X] T031 [US1] Publish matching gate, control, automation and meter bindings in `packages/blue-app/src/main/mixer-mute-solo-runtime.ts`, `packages/blue-app/src/main/runtime-parameter-sync.ts`, `packages/blue-app/src/main/score-automation-runtime-sync.ts`, `packages/blue-app/src/main/meter-binding.ts` and `packages/blue-app/src/renderer/stores/meter-store.ts`. “Only the confirmed incarnation may consume a write or publish a meter.” Refresh on adoption and keep unaffected readings.
- [X] T032 [US1] Support cancellable owner-scoped Send amount previews via `packages/blue-app/src/shared/project-editor/contract.ts`, `packages/blue-app/src/preload/preload.ts`, `packages/blue-app/src/main/main.ts` and `packages/blue-app/src/main/mixer-gain-preview.ts`. Validate sender, revision and phase. Cover Escape before transport, stale writes and rollback in `packages/blue-app/src/main/mixer-gain-preview.test.ts`.
- [X] T033 [US1] Choose the destination before creating any Send in `packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx`. Use one committed amount gesture in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx`. Integrate accessible feedback and focus in `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx`. Validate stable effect-drop targets in `packages/blue-app/src/main/unified-library/project-adapter.ts`.
- [X] T034 [US1] Prove labeled commit → undo → redo through empty Room, Apply, Library effect, meter identity and save/reopen in `packages/blue-app/src/main/live-mixer-history.integration.test.ts`. Require all T019–T023 checks and the first full null comparison. Record MVP evidence in `specs/132-dynamic-mixer-routing/quickstart.md`.

## Phase 4 · US2 · Taps and outputs (P1)

**Goal** Edit Pre/Post taps, move and copy Sends, change destinations and switch the main output while listening.

**Independent test** Load the saved two-return fixture and perform listening check 2. Require distinct dry and wet paths, enabled and automated behavior, coherent meters and exact Undo/Redo per FR-002, FR-003, FR-005, FR-006 and FR-008.

### Verification

- [X] T035 [P] [US2] Add committed edit, copy, paste, move, bypass, automation, retarget and independent owner tests to `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.test.ts`. Include dirty state and before/after references on Undo/Redo in `packages/blue-app/src/main/live-routing-history.test.ts`.
- [X] T036 [P] [US2] Cover keyboard and pointer moves across the fader, effect and strips, cancel, valid Master choice, copy independence and detached focus in `packages/blue-app/src/renderer/browser/live-routing.browser.test.tsx`.
- [X] T037 [P] [US2] Verify tap arithmetic, retarget at a release, source-output replacement, enabled toggles, pan, surviving delay and intentionally doubled separate paths in `packages/blue-app/src/main/live-routing-parity.integration.test.ts`. Add raw control and stale binding assertions in `native/blue-engine/tests/cpp/test_live_mixer_audio.cpp`.

### Implementation

- [X] T038 [US2] Extend `packages/blue-data/src/mixer/live-routing-plan.ts` and `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` for all ordered Send operations and output choice. “One site per entry, one owner per processor, finite Send amount in [0, 1].” Preserve move identity and independent copy parameters, history labels and automation linkage.
- [X] T039 [US2] Lower arbitrary tap positions and output replacement via `native/blue-engine/src/engine/MixerRoutingPlan.cpp` and `packages/blue-data/src/blue-data/csd-live-routing.ts`. Preserve immediate accumulation at the selected point, distinguish output and parallel tap, support disabled Send reactivation and never retire the surviving return on retarget.
- [X] T040 [US2] Rebind moved and pending controls, resolve amount from current musical time and protect automation from stale previews in `packages/blue-app/src/main/runtime-parameter-sync.ts`, `packages/blue-app/src/main/score-automation-runtime-sync.ts` and `packages/blue-app/src/main/live-routing-reconciliation.ts`. Cover same-block fader, mute, pan and solo edits in `packages/blue-app/src/main/runtime-parameter-sync.test.ts`.
- [X] T041 [US2] Enable Send move across strips and Pre/Post using keyboard command and drag, plus independent Duplicate, Copy and Paste in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx`. Keep invalid choices inaccessible and use the existing clipboard and host portals.
- [X] T042 [US2] Exercise both Track and Orchestra output changes with independent controls, current-clock automation, reload and history in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Confirm T035–T037 including exact performed renders and stale writes.

## Phase 5 · US3 · Nested returns (P2)

**Goal** Allow valid return-to-return edges independent of strip order and reject feedback before publication.

**Independent test** Use the saved delay and reverb fixture in listening check 3. Require same-block downstream audio, unchanged history on invalid changes and actionable recovery on valid capacity failures. Covers FR-003 through FR-006 and FR-009.

### Verification

- [X] T043 [P] [US3] In `packages/blue-app/src/main/live-routing-history.test.ts` exercise hidden feedback via disabled or zero Sends, output, cross-chain move, batch, mixed paste and forged inputs. Reject invalid proposals atomically and allow a valid final batch whose intermediate state would cycle.
- [X] T044 [P] [US3] Test native admission of reverse-order returns, diamond paths and deterministic ties in `native/blue-engine/tests/cpp/test_live_mixer_revision.cpp`. Reject non-topological schedules, conflicting slots and overflow. Confirm no partial adoption and safe capacity recovery.
- [X] T045 [P] [US3] Add verified non-associative sums, named input and cold chained returns to `packages/blue-app/src/main/live-routing-parity.integration.test.ts`. Show that a changed valid tie order and an inserted block of delay both fail exact comparison.

### Implementation

- [X] T046 [US3] Enable complete return traversal in `packages/blue-data/src/mixer/live-routing-plan.ts` using the existing order in `packages/blue-data/src/mixer/mute-solo-policy.ts`. Recalculate all incoming paths, enabled gates and solo reachability per candidate. Preserve distinct taps to the same destination and validate all edges before pruning.
- [X] T047 [US3] Validate and execute the nested schedule in `native/blue-engine/src/engine/MixerRoutingPlan.cpp` and `native/blue-engine/src/csound/LiveMixerHost.cpp`. Require all producers before consumers, complete inputs and a single clear. Keep deterministic effect call order and dense work counts.
- [X] T048 [US3] Show invalid target reasons and prevent cycles in `packages/blue-app/src/shared/mixer-routing-validation.ts` and `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx`. Validate keyboard and paste choices in `packages/blue-app/src/renderer/browser/live-routing.browser.test.tsx`. Keep a valid over-capacity project edit authored and pending.
- [X] T049 [US3] Exercise freeing resources, undoing pending routes, rebase after stale base, concurrent Apply and independent edits through `packages/blue-app/src/main/live-routing-reconciliation.ts` and `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Confirm T043–T045 and restored history and gate behavior.

## Phase 6 · US4 · Rename and removal (P2)

**Goal** Keep the same owners on rename. Remove processing with a short transition and restore with fresh state while the mixer and instruments continue.

**Independent test** Load the long-echo fixture. Perform listening check 4 before, during and after the fade. Compare restored audio, Master fallbacks, the exact fade, clean save, independent reused names and protected writers. Covers FR-004 through FR-011.

### Verification

- [X] T050 [P] [US4] Add rename, removed output and incoming Send repair, same-name replacement, conflicting normalized names and Undo/Redo of all references to `packages/blue-app/src/main/live-routing-history.test.ts`. Verify generated and literal named writers, held versions and an unknown raw global in `packages/blue-data/src/mixer/live-routing-plan.test.ts`.
- [X] T051 [P] [US4] In `native/blue-engine/tests/cpp/test_live_mixer_retirement_audio.cpp` verify populated return removal at the accepted block, nested effects and taps, removed downstream targets, simultaneous removals and fresh restoration. Check repeated reuse, slot pressure, release after the final reader and audio shutdown.
- [X] T052 [P] [US4] Test keyboard rename and deletion, detached focus, old-name reuse and stale meter frames in `packages/blue-app/src/renderer/browser/live-routing.browser.test.tsx` and `packages/blue-app/src/renderer/browser/mixer-metering.browser.test.tsx`.
- [X] T053 [P] [US4] Exercise a long feedback effect, a move followed by removal, rapid Undo/Redo, and independent downstream processors in `packages/blue-app/src/main/live-routing-parity.integration.test.ts`. Detect incorrect transition duration, retained state on removal Undo and doubled paths.

### Implementation

- [X] T054 [US4] Preserve atomic reference repair in `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` and scoped identity through `packages/blue-app/src/main/live-mixer-project.ts`. “Identity survives rename and move. Copy and recreation receive fresh identities.” Carry dependencies from compiled voices including BSB, always-on and retained writers. Defer unsafe live changes without rewriting authored instrument code.
- [X] T055 [US4] Remove populated returns from the schedule in `native/blue-engine/src/engine/MixerRevisionPublication.cpp` and `native/blue-engine/src/engine/MixerRoutingPlan.cpp`. Repoint each incoming output and Send to Master, preserve order and amounts, and discard fades that belonged to the removed strip.
- [X] T056 [US4] Apply the frame-accurate output transition on moves, retargets and removal per the engine contract. Restore removed returns and effects with fresh state. Reclaim processor and strip storage off thread and invalidate stale controls before reuse.
- [X] T057 [US4] Independently express updated routes, wet/dry transitions, Master smoothing and fresh restoration in `packages/blue-data/src/blue-data/csd-performed-mixer.ts` and the CSD mixer generator. Verify the fade endpoint and final silent suffix in the independent comparison.
- [X] T058 [US4] Preserve bindings through rename, retire stale ownership and reset reused meter slots in `packages/blue-app/src/main/meter-binding.ts`, `packages/blue-app/src/main/engine-bridge.ts` and `packages/blue-app/src/renderer/stores/meter-store.ts`. Add keyboard rename and focus restoration in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx`.
- [X] T059 [US4] Verify T050–T053 and exercise protected-writer correction, rapid Undo after removal, Save As, close, reopen, session replacement and resource recovery in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Confirm ordinary Disk Render retains authored behavior independently of pending routes.

## Phase 7 · Polish and cross-cutting concerns

- [X] T060 [P] Run 100 edits and reversals per rate, mode and playback combination across the four workflows with held notes, automation, wraps, Return, seek, pause and independent Apply in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Assert zero missed or duplicate events, stale writes, resets or unintended revisions per SC-001 and SC-003.
- [X] T061 [P] Complete the SC-002 stock matrix in `packages/blue-app/src/main/live-routing-parity.integration.test.ts`. Use relocated clean fixtures, original CSD and timed replay. Report exact frame counts and first mismatches. Require every deliberate negative control from the parity contract and the full post-tail suffix.
- [X] T062 [P] Test capability absence, unready instance, qualified startup, old peers, disabled mixer, unrelated Blue Live and packaged defaults in `packages/blue-app/src/main/shared-playback-compatibility.integration.test.ts`. Keep the Spec 131 pending-route cases for unsupported peers and exercise the live path in `packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts`.
- [X] T063 [P] Add routing workload selection, paired evidence and negative trace tests to `packages/blue-app/src/main/live-mixer.performance.test.ts`, `packages/blue-app/src/test-support/live-mixer-workload.ts`, `scripts/run-performance-tests.mjs` and `scripts/run-performance-tests.test.mjs`. Use BLUE_LIVE_MIXER_ROUTING=1. Register opt-in controls and evidence format in `docs/performance-testing.md`.
- [X] T064 Require all functional route comparisons and profiles in `.github/workflows/audio-clip-correctness.yml`. Use BLUE_REQUIRE_LIVE_ROUTING_TESTS=1, verify actual loaded versions, archive failure evidence, keep unrelated checks independent and separate long scenarios without dropping coverage or adding timing thresholds.
- [X] T065 Update `docs/manual/mixer.qmd`, `docs/manual/orchestra.qmd`, `docs/manual/clips.qmd`, `docs/blue-engine.md` and `native/blue-engine/README.md` with available routing, direct-to-Room steps, recovery, ownership, Csound ordering and packaged limits. Preserve applicable notices. Remove outdated blanket restart advice only where capability applies.
- [ ] T066 Run the functional and build commands in `specs/132-dynamic-mixer-routing/quickstart.md`. Confirm that `packages/blue-app/scripts/verify-live-orchestra.mjs` and `packages/blue-app/scripts/verify-packaged-app.mjs` still pass on matched builds. Record counts, skips, evidence, native timing exceptions and every failure. Verify desktop keyboard, accessible feedback, popout dismissal and normal-size layouts in both modes. Link SC-001 through SC-003 results from `specs/132-dynamic-mixer-routing/spec.md`.
- [ ] T067 Collect SC-004 measurements per `specs/132-dynamic-mixer-routing/contracts/parity.md` on matched packaged platforms, rates, buffers, lifetimes and workloads. Record raw locations, CPU, deadlines, continuity, failed trials and verdicts in `specs/132-dynamic-mixer-routing/quickstart.md`. Leave missing profiles open.
- [X] T068 Verify default availability against host capability and instance readiness in `packages/blue-app/src/main/main.ts`, `packages/blue-app/src/main/engine-bridge.ts` and `native/blue-engine/src/protocol/Capabilities.cpp`. Rerun fallback, staged packages and all affected checks before recording release verification in `specs/132-dynamic-mixer-routing/spec.md`.

## Dependencies and execution order

- T001 precedes T002–T004. T002 records the current local result independently of T004. Keep T004 as a separate CI repair and verify it before using the qualified jobs. T005–T010 use the setup fixtures and can proceed together. T011 → T012 owns portable validation and history. T013, T014 and T015 can proceed concurrently after the contract tests. T016 → T017 needs T013–T014. T018 uses T011 and T013–T017. Finish Phase 2 before connecting live behavior.
- US1 supplies the common publishing and ownership path. After T034 the US2 and US3 tests can be authored independently using saved fixtures. Integrate US2 before US3 because both extend Send dispatch. US4 requires the nested destination and identity rules. Each story can be verified separately without a prior manual session.
- Within each story run its verification group first, in parallel where marked, and establish the failing baseline. Implement in task order. Repeat the group and affected earlier regressions before advancing. After T059 run T060–T063 in parallel, then T064–T068 in order. Hardware availability limits qualification, not functional test execution.

## Parallel examples

| Story | Independent work after prerequisites |
| --- | --- |
| US1 | T019 browser, T020 staged workflow, T021 audio reference, T022 native coincidence and T023 reconciliation |
| US2 | T035 history, T036 keyboard and drag, T037 signal and control tests |
| US3 | T043 invalid edits, T044 native limits, T045 order-sensitive comparisons |
| US4 | T050 references, T051 retirement, T052 window feedback, T053 independent render |

## Implementation strategy

Demonstrate the dry-to-Room path through T034 first. A successful MVP includes a real wet signal, no temporary parallel Master path, audible history, handoff and exact replay. Keep unimplemented route classes on the existing pending path. Expand to taps, then nested returns, then populated removal. Collect physical device evidence separately from null-audio checks.

## Phase 8: Convergence

- [X] T069 Fall back to the existing mixer before startup if the optional route scratch pool cannot hold the installed strip layout, and verify the exact storage boundary per FR-001 (partial)
- [X] T070 Verify startup strip and Send incarnations and full site ownership before adopting controls or meters, with stale-layout tests per FR-006 (partial)
- [X] T071 Initialize a saved disabled Send's performed gate closed and verify its first enabled block against stock Csound per US1/AC3 (partial)

## Phase 9: Convergence

- [X] T072 Bind newly authored Send and return automation to the confirmed live owner at the current beat, and verify the first block, moves, Undo, cancellation and stale writes after slot reuse to finish T040 per FR-006 (partial)
- [X] T073 Extend T061 with a coincident instrument Apply and routing change using relocated audio media, comparing every channel and the full tail with one independent stock render and a deliberately late switch per SC-002 (partial)
- [ ] T074 Complete T067 on controlled packaged macOS, Windows and Linux hosts with paired CPU, driver and audio evidence at both rates and buffer sizes, retaining failures and tracing any discontinuities per SC-004 (partial)
- [ ] T075 Complete the native keyboard and accessibility portion of T066 for all four stories in both engine modes and window arrangements, recording IME composition, cancellation, focus recovery and pending feedback per SC-003 (partial)
- [X] T076 Run the updated required routing workflow and packaged checks against one candidate revision on all three platforms, recording actual runtime versions, readiness and fallback results per T068.

## Phase 10 · Review follow-up

- [X] T077 [P] Ramp a newly added or enabled Send from zero once with the existing 5 ms gate and match the independent disk reconstruction per FR-005.
- [X] T078 [P] Replace eager Csound meter creation for every reserved return lane with bounded native storage, and verify wide layouts and stale ownership per FR-006.
- [X] T079 [P] Cancel Send previews on external amount changes, handle failed and non-primary captures and exercise rollback per FR-008.
- [X] T080 [P] Update meter clip labels and titles on clip and reset without per-frame component rendering per FR-006 and FR-010.

## Phase 11: Convergence

- [X] T081 Extend the automated return case in `packages/blue-app/src/main/live-routing-controls.integration.test.ts` beyond the move. Record effective frames for the Send curve edit and release to fixed gain, replay through the full tail and silent suffix in one independent stock CSD, and reject a one-block-late control change per FR-011 and SC-002 (partial)
- [ ] T082 Complete T067 and T074 on matched packaged macOS, Windows and Linux hosts. Record paired 48-insert CPU, deadlines and audio continuity at both rates and buffer sizes, retain failures and investigate the previously recorded macOS silent buffer per SC-004 (partial)
- [ ] T083 Complete T066 and T075 by exercising all four stories by keyboard on each native desktop in both engine modes and window arrangements. Record IME composition, cancellation, focus recovery and accessible meter and pending feedback per FR-010 and SC-003 (partial)
- [X] T084 Complete T068 and T076 on one candidate revision. Run the required routing workflow and packaged checks on macOS, Windows and Linux and record loaded Csound versions, session readiness, optional automation negotiation and older-peer fallback per T068.

## Phase 12: Convergence

- [ ] T085 Complete the T082 device matrix with measured 48-insert CPU deltas and per-callback audio and deadline evidence on all three desktops. Keep the silent buffer at frame 77,056 open until explained by a correlated trace per SC-004 (partial)
- [ ] T086 Complete T083 beyond the packaged keyboard checks. Exercise all four stories with native IME composition, physical shortcuts and a screen reader on macOS, Linux and Windows in both modes and window arrangements per FR-010 and SC-003 (partial)
- [X] T087 Complete T084 on one candidate revision. Retain the Windows, macOS and Linux package and required routing results, loaded Csound versions, instance readiness, route automation negotiation and older-peer fallback evidence per T068.

T068, T076, T084 and T087 have [three-platform evidence for `f0eba168a`](quickstart.md#cross-platform-routing-evidence). Physical and native accessibility tasks remain open.
