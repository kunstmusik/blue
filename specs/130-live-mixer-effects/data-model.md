# Data model and lifetime

## Ownership

| Domain | Identity and contents | Owner and lifetime |
| --- | --- | --- |
| Authored chain | Channel ID, Pre or Post, ordered effect and send entry IDs, effect definitions, widgets and parameters | Main-process `BlueData` and `ProjectHistory`. Existing XML saves authored content. History sidecars preserve editor IDs for the open document. |
| Desired mix | Project document, committed revision, detached descriptions of every affected chain, desired definitions, binding keys and ordered taps | Main, derived at commit/Undo/Redo. A newer revision may supersede preparation. Track deferred gesture groups by affected stable IDs and reconcile applicable changes against the actually audible graph. |
| Prepared mix | Session generation, request ID, base audible revision, desired revision, immutable operation order, required definitions/resources, validated controls and gate/layout mappings | Control worker, then one pending native publication. A stale or rejected request releases its private resources away from the audio thread. |
| Processor | Authored entry ID plus native incarnation, private dependency/version handles, bindings and layout, processing storage | One owner in the running Csound mixer. Referenced by the current or a pending mix. A move changes its position. Pasted copies get distinct owners. |
| Fade and bypass | Processor incarnation, original strip and chain, successor IDs, adoption frame, initial wet gain and last adopted controls. | Native mixer. Removal retires the processor after its fade. Disable retains the installed processor with DSP paused after its fade. |
| Application receipt | Request ID, session generation, base and adopted revisions, actual starting sample frame and within-frame order, resolved edit payload reference | Native boundary is authoritative. Main consumes receipts and updates the active binding map once. Qualification records them outside the project. |

## Validation and resource invariants

Use the existing wire's checked integer/frame conventions. Apply these rules at the first owning boundary and cover them in tests.

- **I1.** One authored effect ID occurs at most once across the active mix. A copy gets a new effect ID. A move keeps its effect ID.
- **I2.** A revision applies only to its document, engine generation and base audible revision. Each request has at most one terminal result.
- **I3.** One processor runs at most once per control block. Each bus sums in authored order and clears once.
- **I4.** A binding belongs to an effect ID, widget or parameter ID, property and incarnation. A stale write cannot target a different owner.
- **I5.** Edit fades are sample-linear and last `max(2, round(sampleRate × 0.010))` samples.
- **I6.** Pending operations, active, bypassed and fading slots, completion records and retained definitions have finite negotiated bounds. Reserve capacity before admission.
- **I7.** An applied receipt records a nonnegative sample frame and an order unique within that frame.

Reject duplicate or missing owners, unresolved taps or controls, size overflow, incompatible channel signatures, disallowed dependency side effects and excessive resource demands before installing a graph. An effect added while disabled is represented in the authored order and consumes no active DSP. Unused, active, bypassed, fading, reclaimable and quarantined storage have distinct meanings. Generation tags fence disposal and reuse. Support sustained add/remove cycles using an independently qualified reuse or bank replacement strategy. Exhaustion may decline a burst while effects in flight occupy capacity. Permanently consuming a fresh slot or new UDO name on each successful edit fails the sustained-use requirement.

## Revision and transport order

A commit or history replay sets a new desired revision. Preserve the atomic gesture group for a declined edit, including both endpoints of a move. Compare stable owners, dependencies and anchors with the actual audible graph. A later gesture that uses independent owners/dependencies and resolvable anchors may apply while the declined group remains authored. A gesture that requires a missing owner, refers to an unresolved anchor or depends on the declined topology stays deferred as a whole. A correction may replace that group, and Undo may cancel it without an audio change. Track only current outstanding differences, not an ever-growing log of unsuccessful edits. An audible revision can therefore be a projection of a particular document revision; a receipt never asserts that every authored difference is sounding. Main prepares an effect-only change against the audible revision. A validated candidate can be queued. At the first eligible control block, native adopts one complete candidate for the whole mixer. A completion for successful processing identifies the first affected frame. Failures before application are terminal for that request and leave audible ownership intact. Do not acknowledge a partially installed or silently failed change. If a newer edit races an irrevocable application, consume the actual receipt then reconcile from that state. Apply stale fences to pending control writes as well.

An effect edit never moves the Score playhead or clip clock. At a shared boundary the mixer uses the new operation order for all source samples of that block, including notes or clip/Score handoffs already due there. Existing ordering between sources, notes and control automation is preserved. Retained Audio On can continue tails after transport Stop. When Render on Play closes audio, use its existing release policy. Audio Off, device loss, project switch and engine shutdown invalidate the generation, cancel preparations and release all graph owners. The next cold start uses the saved or currently authored mix and fresh DSP state.

## Bypass, removal and restoration

1. At the applied boundary, disable or remove the effect from the active chain. Keep a fading call at its former boundary with live input and the last adopted controls. Anchor it before the first surviving successor in that strip and chain, or at the end of the chain. Keep the relative order of overlapping fades. Route each blended result through surviving downstream effects and Sends once.
2. Let `F = max(2, round(sampleRate × 0.010))`. At relative sample `i` from 0 through `F−1`, compute `dry + (wet − dry) × gain` with `gain = g × (F−1−i)/(F−1)`. Start from the existing wet gain `g`, normally 1. After the fade use dry audio and stop visiting the old processor. Release a removed processor after its last audio reader finishes. A disabled processor retains its state and slot for the session. An effect first placed disabled gets a processor when first enabled.
3. On Enable, refresh controls at the current musical position and ramp from the wet gain at the adoption frame to unity over `F` samples. Enable after the fade starts at zero. Adding a new effect and Undo of removal start with fresh processing state and fade in from dry. Reuse of proven history-free storage may reverse an in-progress removal fade in place. Redo and rapid toggles use the wet gain at the new adoption frame.
4. A move processes the retained effect once at its new position. Smooth a discontinuity in the Master output by applying the difference between the last output sample and the first sample of the new mix, then tapering that correction to zero over `F` samples. A fresh replacement that supersedes an in-progress removal fade uses the same smoothing.
5. A stereo effect still fading out retains the stereo processing layout through its last block. A mono Track returns to its normal panner at the next block without a stereo owner. Smooth the output step when the panner law changes. Preserve channel width and the usual saved-project pan law.

## Save, replay and recovery

Project Save writes the authored chain even during preparation or after a declined live transition. A normal disk render starts from that chain. DSP storage, pending revisions, frame receipts and fades are disposable. The performed-reference harness separately records accepted frames and operation order against a known initial project. Undo changes authored history and asks for a new audible state. It never rewinds source time or recreates the previous processor history. [Mixer history contract](contracts/mixer-history.md)
