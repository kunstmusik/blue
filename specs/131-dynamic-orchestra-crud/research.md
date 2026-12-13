# Research decisions for live instrument edits

Baseline `c230cb85c`. These decisions describe a design and its proof obligations. No new acoustic or device result is claimed here.

## 1. Separate the project from the sound

**Decision.** Use explicit Apply to Audio for body text. Structural actions reconcile automatically. Keep the last accepted project-audio projection per session. Follow [the document bridge](../../packages/blue-app/src/shared/project-editor/patch-document.ts), [history](../../packages/blue-app/src/main/project-history.ts) and [reconciliation](../../packages/blue-app/src/main/project-runtime-reconciliation.ts). Apply the projection to detached input for *all* running Score revisions, Clips preparation, checks, seeks and mixer reconciliation. Fresh opens and normal Disk exports read authored content.

**Rationale.** A text patch currently reaches the normal document path. [Shared playback](../../packages/blue-app/src/main/shared-project-playback.ts) compares a full startup signature that includes compiled instruments. Unfinished code could block an unrelated Clip launch. A candidate must include only the requested change and dependent items. Compare the remaining fixed program exactly, retaining the old guard for every unaccounted difference.

**Alternatives considered.** A typing timer or blur changes the sound without permission. Delaying the document edit loses ordinary Save and Undo. Ignoring signature changes admits unrelated global or route edits.

## 2. Track identity through history

**Decision.** Use main's [history node identity](../../packages/blue-app/src/shared/project-editor/history-node-identity.ts) for an assignment, scoped to its document, and the stable group and Track identity for embedded instruments. Verify preservation through history copies, structural restores and replacement. Allocate new keys on duplication. Keep the display ID and compiled address separate.

**Rationale.** [InstrumentAssignment](../../packages/blue-data/src/instruments/instrument-assignment.ts) stores ID, enabled state and instrument. [Arrangement](../../packages/blue-data/src/arrangement.ts) can resort or decline an ID. Today's patch path can still rename a channel after a declined ID change. Validate the entire operation before touching Use, ID or channel. Preserve original target and assignability before [Track substitution](../../packages/blue-data/src/score/score-generation-options.ts).

**Alternatives considered.** Row index, name, body hash and ID-derived editor keys all alias across ordinary edits. Adding a persistent ID would require unnecessary format work.

## 3. Keep Java and disk behavior observable

**Decision.** Keep ordinary CSD generation and resource loaders intact. At Java Blue revision `3ca3f40579c48a023299a68130d8ab6b9e950974`, inspect `blue-core/src/main/java/blue/Arrangement.java`, `InstrumentAssignment.java`, `orchestra/GenericInstrument.java` and `blue-ui-core/src/main/java/blue/ui/core/orchestra/OrchestraTopComponent.java`. Verify existing assignments, missing isEnabled default true, sort, instrument contents and unchanged written score events. Preserve current validation where Java was permissive. No new accepted XML forms or migration. A project, instrument file, Library item and BlueShare payload each keep their own loader.

**Rationale.** The desktop extension is the moment an edited sound takes effect. Normal disk output describes the project as written. A comparison of an interactive sequence also needs its applied edit history. Extend [performed Score reference generation](../../packages/blue-data/src/blue-data/shared-playback-reference.ts) alongside [performed mixer edits](../../packages/blue-data/src/blue-data/csd-performed-mixer.ts). A separate clean stock render must need neither Blue host opcodes nor cached private definitions.

**Alternatives considered.** Rendering only the final project discards earlier notes. Recording and replaying the captured master tests no synthesis. Both miss incorrect revision selection.

## 4. Prepare privately in the same Csound instance

**Decision.** Generate a bounded ordered set of private source addresses at startup for eligible sessions. Compile a qualified body revision into an inactive address on the control side. Check actual identity, dependencies, ordering, capacity and readiness before publication. Serialize compiler access with [cold mixer preparation](../../native/blue-engine/src/csound/StockColdMixer.cpp). Keep the public live-code guards. The compiler's merge and Blue's decision to admit attacks are distinct.

**Rationale.** In an earlier feasibility experiment, an onset during the gap between public recompilation and intended adoption heard a replacement too soon. A deletion in that gap suppressed an old note. A private target prevented early access but exposed a different raw p1. Reproduce both as negative controls. [Csound's compiler interface](https://github.com/csound/csound/blob/1a2665f95a96996a24049d18a6bc7e8a24914693/include/csound.h#L683-L696) describes compilation and merge. A successful call does not establish the musical boundary. [Csound's i statement](https://csound.com/manual/scoregens/i/) assigns meaning to fractional IDs, ordering, ties and releases. Retain authored p-fields exactly. [RuntimeScoreHost](../../native/blue-engine/src/csound/RuntimeScoreHost.cpp) currently binds a shared voice to its raw target and restores p2 and p3. Extend binding to distinguish the private dispatch from the authored fields. Verify p1 through initialization, performance and release without changing the host's tie key.

**Alternatives considered.** Replacing a public number immediately, turning off a whole number or borrowing fractional IDs risks early changes, collisions and wrong releases. Multiple engines introduce a second mixing and timing model. Keep a single performer and no UGEN dependency.

## 5. Preserve timing and mixer topology

**Decision.** Require actual source order, same-block summation and the original relationship to helpers and BlueMixer. Use reserved ordered address ranges for eligible sources with room to overlap versions. Preallocate a small pool of dormant neutral source strips in the editable mixer for qualifying new assignments. Existing Track strips retain their route. Never borrow effect storage for source voices.

**Rationale.** [Csound named instruments](https://csound.com/manual/orch/instruments/) can take unused numbers. In a sparse 1/100 probe the mixer occupied 2 and a source impulse arrived one control period later than in a dense 1/2 render. Reordering only realtime output breaks parity. [Generated mixer code](../../packages/blue-data/src/blue-data/csd-mixer-codegen.ts) fixes source channels, buses and processing sites at startup. Check both static and performed results including fractional and simultaneous starts. No admission if an order or strip change cannot be represented exactly.

**Alternatives considered.** Appending a named source, putting the mixer last in all historical projects or sorting dispatch without checking *active processing* can change the sound. Arbitrary new buses, sends, helper and automation layouts require reopening.

## 6. Qualify a useful subset and prove it before enabling it

**Decision.** Support the shared scheduler used for Score on projects with Tracks, Clips alone and both together. Keep the intact stock Score, legacy players and independent Blue Live paths usable. Extend capabilities only for qualified sessions. Separate schedulability from replaceability and let Csound compile local expressions. Preserve existing parameter writes on their own path. See [eligibility](contracts/engine.md) and [measurement](contracts/parity.md).

**Rationale.** Shared Score and Clip validators currently require finite untied notes. A held note in these tests can be a long finite activation still in release. A disposable instrument number from [Score compilation](../../packages/blue-data/src/score/score.ts) or a precompiled [Clip cycle](../../packages/blue-data/src/clips/clip-playback.ts) cannot identify a future Track target. A no-Track stock Score feeds Csound directly. It cannot intercept every attack. The same editor must explain these limits.

**Alternatives considered.** Relaxing numeric validation, changing timing on a live loop, or restarting silently would hide coverage gaps. Arbitrary init side effects cannot be rolled back. Bound source preparation before touching the performer and keep the user in control of reopening.

### Revised admission decision

The [parsed orchestra investigation](orchestra-tree.md) tests which checks Csound can take over, including the consequences of discarding a draft on a running instance.

The original source grammar rejected the ordinary filter call `asig = zdf_ladder(asig, 800, 0.5)`. On Apply the active version survived, but at startup this disqualified the whole private layout. An adjacent BlueSynthBuilder then lost the translation of its local `timek:k()` clock. The stock playback path restarted the transport on each wrap. Adding individual filters to the grammar would repeat this problem with the next DSP expression.

Blue now keeps three decisions separate.

1. Ordinary project generation expands the authored body and mixer routing. Disk rendering continues to use project text.
2. The shared scheduler can keep a source fixed if it can preserve address semantics, timing and routing. This includes a layout with no editable bodies. A source that can schedule another instrument by physical number still needs separate analysis.
3. Replacement requires a single private voice with an unchanged route. Blue checks its boundaries and Csound resolves local syntax and types. Native preparation checks for an actual replacement of the intended inactive template. A failed compilation that leaves the template unchanged can reuse its slot. Publication remains a separate audio-block decision.

An existing UDO or global symbol is not automatically compatible. The ordinary Generic generator can rename an opcode, and an unchanged UDO can schedule another instrument or write shared state. Before allowing those references, bind the resolved name, full dependency closure and initialization order to the startup signature. Compare the result with the ordinary performed CSD. Changes to definitions, startup globals, topology and audio settings remain separate operations.

The implementation uses original Blue code within the existing MIT data and engine scopes and GPL application scope. The generated scope table comes from the Blue Engine header. No new dependency or third-party source was introduced.

## 7. Test the timing hazard directly

**Decision.** Make the first deliverable a reproducible null-output comparison through the stock engine. A local planning probe on macOS Csound 7.1.0 gave a writer number 1, a consuming and clearing mixer number 2 and a newly named writer number 3. Output was 0.125 in block one and 0.375 in block two. The added 0.25 had missed its intended block. Recreate in the committed regression suite with independent controls, including an intentionally late edit.

The companion sequential probe put the first writer at 16, an inactive replacement at 17 and the mixer at 64. The output stayed at 0.125 through compilation, reached 0.375 during overlap and fell to 0.25 after the old voice expired. This observation supports investigating fixed numeric placement. It does not establish polyphonic ordering, rollback, template reuse or deadlines.

**Rationale.** [Spec 129](../129-shared-score-clips-playback/contracts/parity.md) requires exact master samples. [Spec 130](../130-live-mixer-effects/contracts/mixer-revision.md) provides bounded preparation, retirement and evidence patterns. Current device thread scheduling helps headroom but cannot guarantee a safe compiler merge. Include the [native merge workload](../../native/blue-engine/tests/fixtures/live-mixer/README.md) when testing contention.

**Alternatives considered.** A unit pass or smooth listening alone misses a one-block shift, stale release or a rare deadline miss. Test the functional matrix automatically and measure physical callbacks separately.

### Stock control results

The disposable `OrchestraOrderTests` passes on macOS arm64 with stock double-precision Csound
7.1.0 (`af9c7fcbbc43865cced75663e66594dc8b8d5a12`), stereo 48 kHz and ksmps 64. Public
recompilation changed the next pre-adoption block from 0.25 to 0.375 while the original
voice retained its 0.125 value. With sparse source IDs 1 and 100, a named mixer received
2 and the newly named writer received 3. The new writer reached the mixer one block later
than a numeric writer at 2 with the mixer at 3. An uncorrected private dispatch of 17.25
exposed 17.25 in the source where the authors supplied 1.25.

At reserved addresses 16 and 17, a build or preparation fence leaves the original and the
following source at 48 audible. The original and the replacement sound together at their
intended overlap, through direct output and through a consuming mixer at 64, both before
and after a warm-up block. A retired address can be compiled again after its original note
has ended and a quiet block has completed. This verifies behavior of the stock template
replacement, with the original instance completely retired before address reuse.

The separate-version arrangement reproduces non-associative sums for equal fractional p1
and for increasing fractional p1. When a new p1 sorts between two surviving older notes,
the private arrangement sums a 2⁻⁵⁶ term last while stock sums it between 0.5 and −0.5.
The private and ordinary results then differ. Stock's active list sorts by instrument
number and then p1, leaving existing equal-p1 notes ahead of a new one. A publication
requires a reserved address higher than the prior leased addresses and a guarantee that an
attack routed to the new definition cannot sort before a surviving voice for that owner.
A competing schedule change must respect the same guarantee while older voices drain.
See [the measured build's insertion order](https://github.com/csound/csound/blob/af9c7fcbbc43865cced75663e66594dc8b8d5a12/Engine/insert.c#L2187-L2204).

For the non-realtime Csound mode required by the shared host, the synchronous stock merge
acquires its API and init-pass locks. Blue must serialize compiler callers and leave its own
callback free of compiler or worker locks. These controls record the stock lock path and
functional behavior. They supply no device deadline measurements. See
[the measured build's merge path](https://github.com/csound/csound/blob/af9c7fcbbc43865cced75663e66594dc8b8d5a12/Engine/csound_orc_compile.c#L2904-L2928).

The native probe also ran against T016's actual generated `makeLiveOrchestraFixture`
startup CSD and approved candidate body. Dense 1/2 and sparse 1/100 both passed with the
mixer disabled and with the editable mixer, cold opcode bank and cold instrument bank
present. Each profile passed from the first block and with a 16-block warm prefix. The
first 20 blocks matched the no-edit run sample for sample, including the four blocks after
private compile and before adoption. A later note at the same fractional p1 then heard
the replacement. Releasing the earlier activation left its peer sounding. The earlier
lease survived deinit until host acknowledgement, at which point its activation handle
became stale and its address became available for a later compile. The cold helper names
resolved below the first widened source position, leaving all private slots disjoint.

To repeat the generated-layout check, use `prepareSharedScore` with `liveOrchestra: {}` on
`makeLiveOrchestraFixture({ mixing, sparse })`, supplying `liveMixer: { coldBank: true,
coldInstrumentBank: true }` for the mix runs. Save `startup.csdText` and the result of
`prepareLiveOrchestraCandidate` for `orchestraTestBodies.revision` as separate files. Run
`BLUE_TEST_LIVE_ORCHESTRA=1 test_orchestra_order startup.csd revised.body 2`, substituting
`100` for the sparse lead. This probe exercises stock host activation and same-activation
release. The independent performed reference and application command path have separate tests.

The same generated runs refused an external scheduling operation before stock compilation,
then recorded a stock `xtratim` type error without switching the accepted address. Each
cold direct and mixed dense/sparse run then completed 100 successive private preparations
and adoptions using reclaimed addresses. The attempt count included the stock type error,
while the rejected external operation did not reach the compiler.
