# Research decisions for dynamic mixer routing

Reviewed the `3bb23311d` worktree and the local Java reference on 2026-12-12. This is design evidence. The implementation must run the probes and acceptance cases in [quickstart](quickstart.md).

## The Room failure spans three layers

**Decision** Extend the existing live mixer to admit whole routes in one project engine. Preserve Spec 130's effect ownership and Spec 131's separation between authored and confirmed changes.

**Rationale** [Main](../../packages/blue-app/src/main/live-mixer-reconciliation.ts) explicitly defers differing site counts and touched Sends. [Native publication](../../native/blue-engine/src/engine/MixerRevisionPublication.cpp) requires the original number of sites, all startup Sends and their assigned sites. [Generated Csound](../../packages/blue-data/src/blue-data/csd-mixer-codegen.ts) emits one block per startup strip with literal destinations, gates, panners and meter names. Even an empty new return needs an executable pair of chains. [Existing regression tests](../../packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts) deliberately assert pending routes while Apply and looping continue. Preserve these cases for an older peer and add a capable variant.

**Alternatives** Removing the warning alone cannot add an audible destination. Reopening Project Audio restarts voices and can apply draft source. A second engine changes ordering, lifetime and parity. No new engine, UGEN integration or compilation on a pure route change.

## Saved behavior and ordering

**Decision** Retain the desktop's canonical route edits and saved format. Resolve routes to stable identities before publication. Validate the complete final proposal at the document boundary, including disabled taps. Share pure validation with UI affordances. Keep editor validation separate from legacy loading.

**Rationale** Reviewed Java Blue [Mixer, MixerNode, Channel, EffectsChain and Send](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/mixer) at `3ca3f40579c48a023299a68130d8ab6b9e950974` and mixer history including `46cc5f74`. [Send](../../packages/blue-data/src/mixer/send.ts) preserves destination, level, enabled flag and parameter. Master, amount 1 and enabled are defaults. Keep the existing lowercase master compatibility rule. [Patch handling](../../packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts) redirects incoming outputs and Sends to Master on removal and rewrites references on rename. [UI validation](../../packages/blue-app/src/shared/mixer-routing-validation.ts) alone cannot protect paste, batch, history or IPC. [Mute/solo policy](../../packages/blue-data/src/mixer/mute-solo-policy.ts) computes audible edges and skips some invalid edges, so it cannot prove full edit validity.

**Alternatives** Name keys alias replacements and make renaming destructive. A new ID in XML would change existing resource contracts unnecessarily. An arbitrary topological sort can change floating-point sums. Keep source order, then the exact saved return traversal (visit display order, output before ordered Sends, reverse postorder), then Master. Validate cycles separately before sorting. Preserve distinct taps to the same destination.

## Continuous execution and capacity

**Decision** Keep generated BlueMixer, fixed source ingress and the persistent effect racks. Add bounded bus buffers and a schedule selected at performance time. Use a small set of session-local host operations for bus access and schedule lookup. Reuse generated Csound gain, gate, panner and processor math with stable per-owner state. No dynamic dispatch through an i-rate argument.

**Rationale** [LiveMixerHost](../../native/blue-engine/src/csound/LiveMixerHost.cpp) binds existing sites at initialization. [Revision protocol](../../native/blue-engine/src/protocol/MixerRevisionProtocol.h) has a finite chain envelope and its status flags already consume the byte. Negotiate separate capability and messages. A slot represents storage, never execution order. Move references to existing effects. Limit iteration to active routes and effect fades. Seed named startup bus and Master input before additions. Capture actual named writes in [Arrangement](../../packages/blue-data/src/arrangement.ts) and pin destinations while compiled writers may still execute, including held, always-on and retired definitions.

**Alternatives** Pre-emitting every possible connection gives quadratic work. Spare fixed-order returns cannot implement a later strip feeding an earlier one. Recompiling the whole mixer discards effect memory. A shared stateful processing call reused across strips can leak smoothing and meters. Prove per-owner isolation, exact accumulation and fixed storage in a two-return probe before expanding coverage. If a profile fails, keep its existing mixer path.

## History, controls and delayed work

**Decision** Extend the existing main reconciliation owner. Project history materializes the complete after-state once. Main composes valid ready edits against the last confirmed graph and its stable IDs. Keep rejected work and dependent edits pending together while allowing independent controls, inserts, Score changes and Orchestra Apply. Incremental control writes carry ownership and revision. A topology change binds meters and gate state atomically.

**Rationale** [Endpoint capture](../../packages/blue-app/src/main/live-mixer-project.ts) records ordered lists and a Send's target but omits a strip's output. [Runtime classification](../../packages/blue-app/src/main/project-runtime-reconciliation.ts) must distinguish routing fields on channel updates from direct controls. [Gate delivery](../../packages/blue-app/src/main/mixer-mute-solo-runtime.ts) currently expects the startup signature. Ordinal, label and parameter ownership can all change during a move.

**Alternatives** Replaying the entire authored project on the next successful edit may activate failed routes and draft source. Independent per-edge writes expose temporary feedback paths. Use one applied receipt and reconcile lost replies before retry.

**Gesture finding** [Add Send](../../packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx) currently commits Master immediately. At unity this doubles a normal dry signal. Choose the target before commit. Preserve explicit Master and the saved defaults. Extend existing keyboard moves and copy operations to Sends. Name normalization in [Mixer](../../packages/blue-data/src/mixer/mixer.ts) collapses whitespace to underscores. Reject collisions on new edits. Preserve actual compiled dependencies from the existing collection, including generated dropdown substitutions, without editing instrument text.

**Coincident work** [CsoundEngine](../../native/blue-engine/src/engine/CsoundEngine.cpp) supplies a changing-mixer flag to [Orchestra guards](../../native/blue-engine/src/engine/OrchestraRevisionPublication.cpp). A simultaneous compatible Apply can otherwise be refused as stale. Negotiate an ingress dependency fence distinct from route revision for capable sessions. Retain the original guards for changed dependencies and old peers.

## Removal and Undo

**Current decision** Publish the repaired routes and remove the old return from processing at the same boundary. Use a 10 ms correction at Master to smooth the output step. Restore the strip and its authored references with fresh processor state on Undo. Effects on surviving strips keep their histories. [Signal order and transition arithmetic](contracts/engine.md)

### Earlier return-retirement proposal

This earlier proposal described an isolated drain and is superseded by the 10 ms transition above.

**Decision** Remove incoming routes atomically using the current Master fallback. Drain a populated return as one isolated strip with zero input, frozen controls and retained outgoing taps. Process after sources and before live returns, in retirement order. An existing downstream return hears its incoming residual once. Redirect a gone destination to Master. Use the [earlier Spec 130 retirement policy](../130-live-mixer-effects/research.md#earlier-zero-input-retirement-experiments) on each outward contribution. Preserve prior individual insert retirements inside the strip.

**Rationale** Removing a Send leaves the destination processing normally. Removing the destination itself requires retaining its whole chain, including serial state. Silent buffers do not prove that an echo is finished.

**Alternatives** Separately retiring every effect loses signal paths through the removed chain. Duplicating the chain on Undo sums the same tail twice. Routing between retirees risks cycles and accidental input to a dead bus.

## Independent proof

**Decision** Extend the [performed reference](../../packages/blue-data/src/blue-data/csd-performed-mixer.ts) with a stock whole-mixer timeline compiled from original project actions, accepted frame and order. Use one persistent processor call site per incarnation and alternate the surrounding route operations. Independently reconstruct the mix and compare the entire performance including edit transitions and natural releases.

**Rationale** The reference currently rejects changed channel counts and route signatures. Startup-only Send lookup cannot reproduce a newly added Send. A final project render omits prior signal history. The separate ordinary Disk path remains the reference for an unedited mix.

**Alternatives** Native schedules as expected results would reproduce native bugs. Multiple rendered segments reset DSP. Null-device comparisons catch wrong signals but cannot qualify hardware deadlines. Retain [controlled qualification](contracts/parity.md) as a separate gate.

## Native scheduled audio probe

The native routing probe ran against stock double Csound 7.0 and 7.1 on macOS arm64 at 96 kHz, three output lanes and ksmps 17. It added a return and Send mid-performance while a startup return processed direct named input through an unchanged delay. The added return fed the startup return through a dependency that ran opposite its display order. The test compared every lane of each block with an independent stock Csound mixer, including the first wet block, the removal boundary and the delay across both transitions. Only the added return reported its meter. A separate cancellation-sensitive sum proves that the native buffer adds contributions in order.

The same probe compiled and adopted a compatible private Orchestra definition alongside a Room revision. The held and new notes reached the new Send during the claimed block. Both receipts identified that frame with Mixer order 0 and Orchestra order 1. Attempting to change the source's compiled ingress to a named return failed admission. The publication test covers a claimed route with an unperformed block and checks that the prior route remains audible in the publisher state.

The probe allocates scratch and meter storage before playback. It walks only prepared active strips during the mixer pass and retains the existing effect publisher and cold processor bank. In this prototype, Undo through an empty Room could encounter a previous insert still holding an audible release. The engine reported retryable processor capacity until that release finished. Physical callback and CPU qualification are separate tasks.

## Panning a return created during playback

A strip compiled at startup has control channels for its complete panner.
A return created later receives only a Balance value in the v1 routing graph.
The generated return branch uses Balance, full width and hard left and right
positions. Keep the pending diagnostic for Stereo Pan and Dual Pan until the
running mixer can adopt the complete setting. Reopening Project Audio compiles
the return with its saved controls.

**Proposed extension.** Negotiate a versioned routing payload and confirm that
the startup CSD actually compiled the matching opcode. Keep v1 status and
candidate bytes unchanged for older clients. Include mode, width and both
Dual Pan positions in each new strip record. Adopt these values together with
the route, owner incarnation and revision. A second write to an unscoped
Csound channel could update a different return after slot reuse.

1. Preserve the full panner in project snapshots, compound edits, Undo and
   Redo. Publish the mode with the graph. Give width and each Dual Pan leg
   the same scoped preview and cancellation rules as Balance. Keep automation
   on a new owner pending until the scheduler can bind its lanes.
2. Read the published controls in the generated return branch. Reuse the
   startup Csound panner after Post Sends with the project law and boost.
   Keep startup strips on their existing bindings.
3. Verify both protocol versions, mixed peers, expired previews and slot reuse.
   Compare asymmetric signals through Balance, Stereo Pan and Dual Pan changes
   against one disk CSD. Include a nondefault law, off-center boost, Undo and
   Redo, then reload the saved project and compare ordinary disk output.

The existing Room comparison now uses width 0.9999 on the startup Master.
That case exposed a separate issue in the disk generator. An optimization
discarded matrix terms smaller than 0.0001, including a real crossfeed of
about 0.00007854 at the default −3 dB law. Fixed and automated panners now
use Csound for the same trigonometry. The ordinary and performed disk test
also checks the expected right lane against the unpanned input.
