# Research — Live mixer effects

## Where Spec 129 stopped

Spec 129 keeps one running mixer and its effects alive when a Track switches between Score and Clips. Its scope explicitly defers live structural edits. The original design, *Shared Score and Clips playback in a more interactive Blue*, treats “Live effect and send edits” as a later work item. Its sections “Running an effect chain inside BlueMixer” and “What matched a standalone render” are the source of the experiments below. The original notebook is machine-local. The portable inputs, procedure and expected results used by this specification are included here. [Spec 129](../129-shared-score-clips-playback/spec.md) · [Reproducible probes](probes/README.md)

## What the experiments establish

Both small experiments ran on macOS arm64 with stock double-precision Csound 7, October build `67fc4649e` and December build `1a2665f95`, at 48 kHz and 16 frames per control block. Set the same build, precision, channel order and initial history on both sides of each comparison. SHA-256 covers decoded native-precision stereo samples, and frame numbers are zero-based.

| Experiment | Observed output | What remains to prove |
| --- | --- | --- |
| Blue-generated two-source project, fixed order | Direct and indexed calls matched all 3,088 frames, SHA-256 `7d20886fe72d06e3c61a9b5cfb516e1ac4632ac494a12bd234913a507490fccd`. | Other layouts and shipping code generation. |
| Move a waveshaper across a send and a ringing echo at frame 384, restore at 960 | Host selection matched one flat, score-driven CSD for all 3,088 frames, SHA-256 `4902c80143a96801a32590fa51ad0587bdc2b75cc7bd248f23f85c15879043e4`. Wrong send tap, replacement echo and omitted edit each diverged at frame 384. | Real edit gestures, controls, cross-strip moves and engine receipts. The restore in this experiment is an ordered edit, not an exercise of Blue's Undo stack. |
| Compile a previously unknown stereo UDO at frame 352 and activate a genuinely empty slot at 384 | Both builds matched a flat changed CSD over 1,536 frames, SHA-256 `2b13452e103d525931875d612e3a44a6903b25b1b8ddfe8bea4a83a8e9287c4b`. Omitting the change or replacing the ringing delay differed at 384. Rebinding an occupied, different slot first differed at 400 on the October build. | Publication during device I/O, side-effect-free failure, repeated cold edits, retirement and safe reclamation. |

An earlier fixed-order physical trial used an M3 Pro, CoreAudio at 44.1 kHz, 512 device frames, 64 frames per control block, 48 stateful inserts and live metering. Direct and indexed median callback CPU times were 2.624 and 2.700 ms. Their wall-time p99 values were 2.987 and 3.127 ms. All 1,100 callbacks including warm-up met their deadlines in that run. This establishes a baseline for the cost of dispatch. Release evidence must measure actual edits under load on each platform. [Device acceptance procedure](quickstart.md)

## Choices and alternatives

### Run the effects in the existing Csound performance

**Decision.** Keep effect objects alive in the owning mixer, separate from the list that orders them. Use stock Csound's indexed `perf` in the generated orchestra. Keep direct calls in ordinary Disk output and genuinely fixed sections. Eligible user-editable positions, including empty ones, need an execution point from playback start. A single narrow Blue Engine publisher supplies an entire validated revision to the mixer. DSP, globals, sends, returns and output continue on the original performance. [Mixer generation](../../packages/blue-data/src/blue-data/csd-mixer-codegen.ts) · [Csound opcode-object performance](https://csound.com/manual/opcodes/perf/) · [Csound object-array execution](https://csound.com/manual/opcodes/run/)

**Rationale.** Moving an echo is a change of routing, not a reason to initialize a second delay line. Retaining the owning storage also matters across Pre/Post and cross-strip moves. Keep an owner addressable throughout the mixer even when the execution site changes. Do not pass the object array through a nested dispatcher UDO on the qualified October build. That prototype crashed.

**Alternatives.** Replacing the running mixer loses unrelated DSP state. Two mixers that read and clear the same buses can double or erase samples. Bulk array execution does not supply the required independent order and lifetimes. A separately ordered processor stage in the same Csound instance matched a cold *pre-mix* insertion in an earlier probe. It is a candidate if inline activation cannot meet deadlines, provided it reproduces the exact mid-chain, post-fader and send sites as well. Separate child engines introduce private state and different I/O timing and lack equivalent evidence for this workload.

### Prepare safely, apply once, keep clocks independent

**Decision.** Use a dedicated, negotiated mixer operation at the common native control-block boundary. Separate effect-only revisions from the signatures that validate the compiled source orchestra and audio settings. Keep those validations for concurrent source, bus or settings changes. Bind graph, layout, controls, automation and send gates together. Scope acceptance to a project, engine generation, active graph and unique request. [Native performance loop](../../native/blue-engine/src/engine/CsoundEngine.cpp) · [Publication lifecycle](../../native/blue-engine/src/engine/RuntimeScorePublication.h)

**Rationale.** Generic orchestra compilation currently joins the ordinary perform thread and refuses scheduler-owned sessions. A successful compile can precede failed global initialization. Private/versioned generated symbols and prepared state must be isolated from sounding code until adoption. Loading external resources and probing compatibility belong off the audio callback. Qualify the actual install/initialization step on each runtime, including teardown after failure. When a whole effect cannot be prepared safely, keep its authoring and decline just the live transition.

**Alternatives.** Relaxing all startup signature or opcode checks admits unrelated graph changes. Reusing ordinal names can route a fader, parameter or send to a different owner after insertion. Reopening project audio resets voices and tails. None delivers this feature. [Standalone Clips](../../packages/blue-app/src/main/clip-playback.ts) · [Shared playback](../../packages/blue-app/src/main/shared-project-playback.ts) · [Startup dependencies](../../packages/blue-data/src/blue-data/csd-policy.ts)

### Keep project identity and sounding state separate

**Decision.** Use session-local effect entry IDs already carried by the document bridge, plus a separate lifetime for each sounding processor. Inject the same IDs into detached compilation snapshots. Apply history through the same reconciliation as an edit, with application receipts. A pasted duplicate gets its own owner even when its nested controls have identical names. Restoring a retired insert restores its authored identity with fresh DSP state.

**Rationale.** Blue's mixer editor keeps identities in sidecars and Java XML stores effects in ordered Pre/Post chains. Compiled effect and control names are assigned in traversal order. A control must follow the effect across a move. The label on its former strip or its old generated channel cannot supply that guarantee. Keep the valid project edit if the engine refuses it. Preserve the rejected gesture as one deferred difference so the musician can continue auditioning independent changes on the current audible graph. [Editor identities](../../packages/blue-app/src/shared/project-editor/identity.ts) · [Runtime parameter bindings](../../packages/blue-app/src/main/runtime-parameter-sync.ts) · [History contract](contracts/mixer-history.md)

**Alternatives.** Adding permanent slot IDs to every project or serializing tail buffers changes the file format unnecessarily. Reverting a valid project edit on runtime failure breaks Save and Undo. Reconstructing yesterday's DSP memory on Redo would require rewinding all its inputs.

### Fade mixer edits without keeping removed effects sounding

**Current decision.** Remove and Cut blend the existing processor output to dry over 10 ms and release it. Disable pauses its processor after the same fade. Enable resumes that state, and Undo of deletion restores fresh state. A move retains the processor and smooths the output transition. This lets the composer hear the revised mix immediately and keeps normal playback tails for effects that stay in the mix. The performed Disk reference reconstructs the same transitions from authored edits. [State and ordering rules](data-model.md)

#### Earlier zero-input retirement experiments

The decision below describes the previous behavior and the tests that informed it. The 10-second retirement window and state reuse on early removal Undo were superseded by the 10 ms edit policy above.

**Decision.** Keep one tail contribution at its former chain boundary. Route current dry input through the new chain. Preserve relative order through sends and surviving processors. Cap a removed processor at 10 seconds, including a sample-linear 10-ms final fade. Freeze its last adopted controls while detached. Undo during that lifetime reattaches the live owner. Use the same rules in the performed Disk reference. [State and ordering rules](data-model.md)

**Rationale.** Immediate destruction cuts delays audibly. An energy threshold on its own can discard the silent interval before a late first echo. Indefinite feedback can otherwise occupy a slot forever. Removing two effects must not create a second copy of any downstream stateful processor.

**Alternatives.** Hard-cut, last-sample threshold and unbounded drains each fail one of these cases. Disk Extra render time still sets the requested file endpoint. A performed-reference test explicitly renders long enough to include the tail.

### Test the audio at two distinct starting points

**Decision.** Compare a fresh start against the ordinary direct Disk CSD of the saved project. For an edited performance, use a single independently generated stock Disk CSD that performs the same accepted changes at their acknowledged frames and order. The reference uses explicit flat processor calls, known edit payloads and a score-driven order, independent of the candidate's dispatcher and diff. [Performed Score/Clips reference](../../packages/blue-data/src/blue-data/shared-playback-reference.ts) · [Probe sources](probes/README.md)

**Rationale.** A chorus or reverb depends on all prior samples. Rendering only the final saved order cannot answer what the musician heard before and during a move. Identical source, sample format, plugin version, initial state, automation and render window are preconditions for an exact comparison.

**Alternatives.** A second run of the live dispatcher can share its bug. Visual meters, a green build and a developer machine's offline timing cannot establish audio correctness or a physical device's callback deadline.
