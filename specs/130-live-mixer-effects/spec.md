# Feature Specification: Edit mixer effects during playback

**Feature** 130-live-mixer-effects | **Worktree branch** `codex/clip-launcher` | **Created** 2026-12-08 | **Status** Implementation closed, stable qualification pending

A musician can audition a mixer change in context. Adding, removing or moving an insert while Score or Clips plays must keep the music going, including held notes, clip position and the tails of effects that stay in the mix. Undo and Redo should be as audible as the original edit.

Desktop project audio uses the dynamic mixer when the project mixer is enabled.
Implementation is closed with [automated playback and render evidence](quickstart.md#implementation-closeout).
The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md#physical-audio) retains the device
matrix for SC-004. The historical 256-frame gap remains under
[macOS audio investigation](../../docs/desktop-audio-qualification.md#macos-audio-investigations).

## User Scenarios & Testing

### User Story 1 — Move an effect while listening (P1, first deliverable)

A musician drags a waveshaper across an echo and a reverb send. They hear the difference at the send while the echo is still ringing. This is the smallest useful change that proves ordering and continuity together.

**Independent test.** Play a project with two sounding strips and a Master delay. Move one insert across a send, then move it back. Compare both channels, including the tail after the input ends, against the same performed moves in an independent render.

1. **Given** an active Score or looping Clip, **when** a move takes effect, **then** new audio follows the complete new order at a single boundary. A note on that boundary traverses the new order once. The source keeps its place.
2. **Given** a ringing echo, **when** it is moved within an insert chain, between Pre and Post, or to another compatible strip via the existing move gesture, **then** the same echo continues at the destination. Its settings and automation follow it. The old position stops processing it. A 10 ms transition smooths any output step.
3. **Given** an unrelated strip feeding a return and a Master processor, **when** another strip changes, **then** those processors keep their histories. Meters, gates, fader, pan, sends and outputs reflect the signal at their actual positions.

### User Story 2 — Add a new sound to the mix (P1)

A musician can insert a library effect, including one first encountered after Play, and hear it on the current pass. All inserts run in the existing project Csound instance. Selecting a second copy of the same preset gives the musician independent effect state inside that instance.

**Independent test.** Start with an empty insert position, excite a delay elsewhere, then add a previously unused effect to the playing strip. Compare the first affected sample, both copies' independent settings and the unrelated decay.

1. **Given** an empty or occupied chain, **when** a valid effect is inserted or pasted at a chosen position, **then** the old chain sounds through preparation and the whole new chain takes effect at the next ready audio processing boundary. The new insert fades in from dry over 10 ms. A disabled insert can be placed silently and retains its authored settings.
2. **Given** two instances of the same preset, **when** the musician changes a control on one, **then** only that instance responds. Existing automation continues to reach its intended effect, including across a move.
3. **Given** an invalid effect, a missing dependency or a full processing budget, **when** Blue cannot safely apply the edit, **then** playback continues on the last working mix. The project retains the edit. One actionable message identifies the affected effect and the recovery available. An independent valid edit can still sound while the failed edit remains in the project. Correcting or undoing the failed edit reconciles the affected chain.

### User Story 3 — Remove or bypass an effect without a pop (P1)

A musician can hear the mix without a delay while the same phrase plays. Remove or Cut releases the effect after a brief fade. Disable pauses the installed processor after fading, so Enable can resume it.

**Independent test.** Remove or bypass an excited delay ahead of a send. Keep sending audio and compare the strip, send return and Master through the edit. Exercise adjacent removals, a long feedback effect and a rapid Disable followed by Enable.

1. **Given** a sounding effect, **when** it is deleted or cut, **then** its former position blends from processed to dry audio over 10 ms and releases the processor. Its input and downstream routes use the normal chain order during the fade.
2. **Given** an installed effect, **when** it is disabled, **then** the same fade goes to dry and processing pauses. Enable restores the current controls and fades back from dry or the current fade position, using the retained processor.
3. **Given** several edits in close succession, **when** fades overlap or other entries move, **then** each processor runs at most once per block. Effects that stay in the mix can finish their natural tails. Audio Off, device loss and project closure release the session's processors.

### User Story 4 — Undo, Redo and save what was edited (P1)

A musician compares alternative chains with Undo and Redo while the same passage plays. Saving and reopening reproduces the authored mix. This is also the recovery path for a failed live edit.

**Independent test.** From a saved project, add, move and remove an insert. Undo to the saved state and Redo each operation during playback. Repeat an Undo while a new effect is preparing, during the removal fade, and after the fade ends.

1. **Given** one completed gesture, **when** the musician uses Undo or Redo, **then** one history step restores the corresponding order, effect settings, automation links and project modified status. Playback follows the same live-edit rules. Cancelling a drag or dropping in the original position adds no history step.
2. **Given** Undo of a removal, **when** the restored chain takes effect, **then** the authored effect returns with fresh processing state, including during the removal fade. An effect proven to have no processing history may reuse its original storage. Musical time continues.
3. **Given** several rapid edits, an Undo during preparation, or a change of project, **when** earlier work finishes late, **then** it cannot install an obsolete mix, change the other project, or redirect a control to another effect.
4. **Given** an authored change awaiting or denied live application, **when** the musician saves, **then** Blue writes the current authored chain. Opening it starts from its saved state, with normal validation and fresh processor histories.

### Edge Cases

- Moving across an existing send changes the send's input on that boundary. Moving between strips is one audible operation even when source and destination occur in a different processing order.
- Empty, first, last and disabled positions, identical presets, mixed effect/send selections and inserting into a previously silent strip must have determinate results. An unsupported mixed edit must never sound half-applied.
- Existing notes, pending quantized launches, concurrent Score and Clips, and an edit coincident with a source handoff must keep their timing. Stop follows the project's existing audio lifetime. A deactivated session cannot publish a late edit.
- A missing plugin, incompatible channel layout, failed initialization or exhausted resources must leave the currently audible chain usable and permit further valid edits.

## Requirements

### Functional Requirements

- **FR-001** Support the existing Mixer add, paste, remove, cut, bypass, enable, reorder and move operations for effects while Score plays alone, Clips play alone, and both play in a shared session. Cover the ordinary Score playback choices and both project audio lifetime settings where offered.
- **FR-002** Support editable source strips (Track and Orchestra), subchannels and Master, Pre and Post, including initially empty chains. Preserve the mixer’s existing channel layouts and effect compatibility rules. Report an individual unsupported live configuration with its reason. An otherwise compatible effect cannot be refused merely because its preset was absent at startup.
- **FR-003** Keep project audio, transport, source ownership, clip phase and unrelated voices running throughout accepted edits. Publish one complete audible change at the first processing boundary after preparation is ready. Clip launch quantization applies to launches only.
- **FR-004** A move preserves the identity and processing history of every retained effect. A paste or second insertion creates independent identity, controls and processing history.
- **FR-005** Preserve authored order relative to sends, faders, pan, gates, returns and Master, including summation and metering. Support an atomic move across compatible chain boundaries in the existing Mixer.
- **FR-006** Admit a newly encountered valid effect during playback, including its required definitions and initial control values. Prepare its dependencies and activate the effect in the existing project Csound instance. Keep the prior mix sounding throughout preparation. Apply the new processor at the first ready audio block of that same run. Determine eligibility from actual compatibility and dependencies.
- **FR-007** Crossfade to bypass and release on removal, Cut and Undo of an addition. Crossfade to bypass and suspend processing on Disable. Resume the installed processor with a crossfade on Enable. Follow Story 3 and keep surviving effects running.
- **FR-008** Route surviving and restored controls and automation to the intended effect across reorder, copy, removal and Undo. Respect current musical time when a binding becomes active. Discard obsolete writes.
- **FR-009** Record each durable gesture once in project history. Undo and Redo perform the same audible reconciliation, retain authored identities/references and honor the processor restoration rule in Story 4.
- **FR-010** Preserve the latest authored project across rejected, superseded and pending edits. A failed gesture cannot partially activate or disturb the last working graph. Later independent gestures can take effect without activating the declined change. Present a specific recovery only when an actual operation needs attention.
- **FR-011** Honor project audio lifetime, Stop, Audio Off, device loss and project switch. Bound resources across repeated edits and retire ownership safely so later edits can proceed.
- **FR-012** Saving, opening, exporting and rendering use the canonical project chain. A fresh render reproduces that saved chain. A test replay of the same performed edits must reproduce the live audio, including its history, routing and tails.

### Existing Behavior & Data Compatibility

Blue projects, independently loaded effects, effect libraries and clipboard copies retain their existing formats, settings, ordering and validation rules. The Java Blue mixer supplies the reference for a saved chain. Live changes extend playback behavior in the desktop app. They require no project migration. The opened project owns the authored mix and its Undo history. Live processor memory, pending edits, acknowledgements and in-flight fades expire with the session. [Java mixer reference](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/mixer) · [Project history contract](../103-global-undo-redo/contracts/runtime-reconciliation.md)

### Key Entities

An **effect instance** is one authored use of an effect. A **chain** is an ordered sequence of effects and sends on one side of a strip's fader. An **audible revision** identifies the chain arrangement currently processing sound. A **bypassed effect** retains the DSP state of an installed processor and suspends its processing after the fade.

## Success Criteria

- **SC-001** For each add, remove and move exercised in Score-only, Clips-only and shared playback, there are zero transport restarts, missed or doubled source events, and partial chain changes. Prepared changes take effect at the first eligible audio block.
- **SC-002** In each matched test configuration, every output channel agrees sample for sample with one independently rendered performance over the entire comparison, including existing sends, transition samples and the natural tails of unaffected effects. Deliberate wrong-tap, reset-state and late-edit controls produce a mismatch.
- **SC-003** Every tested gesture, Undo and Redo restores the expected order, settings and saved/modified status. Rapid Undo/Redo, stale work and a refused edit produce zero unwanted audible revisions.
- **SC-004** The 48-insert reference workload uses at most two additional percentage points of one performing core in steady state at 48 kHz and 64 frames per control block. Controlled device runs on macOS, Windows and Linux must meet every callback deadline during real edits, with zero dropped buffers or output timestamp gaps under the declared workload.

## Assumptions

The 10 ms fade is fixed and uses the audio sample clock. **Extra render time** still governs the requested render length and natural end-of-playback tails. Existing sends participate in ordering. Creating or rerouting sends, changing the bus layout, editing an effect's code in place, hot-swapping instruments, and exporting a user-facing performance recording are separate features. [Mixer manual](../../docs/manual/mixer.qmd) · [Shared playback scope](../129-shared-score-clips-playback/spec.md)
