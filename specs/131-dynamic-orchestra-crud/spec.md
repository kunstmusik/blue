# Feature Specification: Dynamic Orchestra CRUD

**Feature Branch** `codex/clip-launcher` · **Created** 2026-12-12 · **Status** Implementation closed, stable qualification pending · **Target** Blue 3.0.0

The 2026-12-12 listening review and [automated playback and render checks](quickstart.md#implementation-closeout)
complete implementation. Eligible sessions negotiate live Orchestra edits
in development and packaged builds. The [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md)
tracks native desktop verification for SC-003 and physical audio qualification for SC-004.

**Input** Add, inspect, revise and retire instruments during Score and Clips playback. Typing edits the project. The composer explicitly chooses **Apply to Audio** or its shortcut to hear a source edit. Structural actions and Undo/Redo reconcile automatically.

## User Scenarios & Testing

### User Story 1 - Revise an instrument while listening (Priority: P1)

A composer edits a lead while a loop, drums and reverb continue. They want to save unfinished code, see which version is playing and decide when to try it.

**Why this priority** This is the smallest useful workflow that proves the separation between writing and performing music.

**Independent test** Sustain a lead, repeat short notes and change the lead's sound twice. Compare the notes before, during and after Apply to Audio.

**Additional playback coverage.** Separate ordinary playback, shared scheduling and live replacement. A fixed Generic may loop on the shared scheduler. Use Csound to validate local DSP including nested filter calls, arrays, conditionals, loops and division. Show the action in all project Orchestra editors and explain unavailability in its tooltip. Support live Generic and BlueSynthBuilder edits using unchanged globals, function tables, UDO definitions, widget bindings and routing. Verify new notes against a single disk CSD in both engine modes. Refuse changed dependencies without interrupting playback. Exercise functional oscillator and stereo output syntax at 44.1 kHz with ksmps 16 alongside an unchanged BlueSynthBuilder. Repeat a four-second phrase on ordinary SoundObject layers in both engine modes. Keep the same run through loop wraps, preserve release and effect state, and start timed inserts with the first musical block. A new notes-only Track can reference existing Orchestra instruments without introducing a new audio route. Creating or replacing an embedded Track instrument remains User Story 4.

**Audio settings and source size.** Follow the [shared playback format](../129-shared-score-clips-playback/contracts/engine.md) in both engine modes. Accept non-power-of-two blocks and mono or multichannel output, including direct output with the Mixer disabled. With the Mixer enabled, match effect widths and disable stereo panning above two channels. Accept long DSP and routing statements. Allow reads of the project rate, block size, input and output counts, full-scale reference and tuning in live DSP. Protect those settings from writes, including in-place loop counters. Enforce the [session compiler budget](contracts/engine.md) on generated code including its wrapper, independently of editor text length. Keep the SC-004 settings as performance benchmarks.

**Acceptance scenarios**

1. **Given** an enabled Generic Instrument, **when** the composer inspects it, changes a comment, types a new body, switches panels and saves, **then** the body is saved, the audio session tracks the unapplied change and the sound continues unchanged. Inspection and comments alone never require Apply.
2. **Given** an unapplied body, **when** the composer uses the action or its displayed keyboard shortcut, **then** the last typed character is included. Notes started before the confirmed change, including those begun during preparation, finish with their old sound and release. Notes starting exactly at the change and later use the replacement once.
3. **Given** an invalid or incompatible body, **when** Apply fails, **then** the project retains the edit, playback keeps its previous sound, and the composer can identify the reason, correct the body and retry without stopping. Repeating Apply on an unchanged sounding version does no work.
4. **Given** two outstanding attempts, **when** the newer edit supersedes the first before it takes effect, **then** the obsolete attempt cannot take effect or clear newer feedback. Undo and Redo of an audible change restore the corresponding sounds for subsequent notes.

### User Story 2 - Add a sound to a running arrangement (Priority: P2)

A composer imports a bass or adds a new instrument without interrupting an existing performance.

**Why this priority** This proves creation during playback, including a sound that was absent at startup.

**Independent test** Start with drums, add a new numbered Generic Instrument, write its body and apply it. Play it from Score and a Clip, then paste a second independent copy.

**Acceptance scenarios**

1. **Given** a running project, **when** the composer adds a blank row, **then** it can be edited immediately. An empty body waits for usable content. A compatible complete import, duplicate, paste, replacement or enable requests automatic preparation.
2. **Given** a newly accepted instrument, **when** a later Score note or launched Clip addresses it, **then** it sounds through the intended channel. Earlier attacks are never replayed. Changing the copy leaves the original intact.
3. **Given** an invalid import or conflicting ID, **when** the operation is rejected, **then** the arrangement, history and sound are unchanged. A valid project edit that cannot go live remains saved with a specific recovery action.

### User Story 3 - Disable, remove and renumber safely (Priority: P2)

A composer reorganizes instruments while earlier notes are still ringing.

**Why this priority** Reuse of an ID must never release the wrong note or redirect an old launch.

**Independent test** Hold two notes with the same instrument and note identifier across a change. Disable, re-enable, renumber and remove the instrument. Reuse the old ID, release the notes separately, then undo and redo.

**Acceptance scenarios**

1. **Given** a supported retirement, **when** Use is cleared, an assignment is cut or removed, **then** no new attack starts on that retired assignment from the change onward. Sounding notes retain their routes through release. A queued scene that now lacks a required target fails as a group with a reason.
2. **Given** a legal renumber, **when** it takes effect, **then** the matching mixer association follows the assignment, written score text retains its IDs and only correctly addressed new notes reach the new ID. Unresolved references are identified before an unsafe change can sound.
3. **Given** an ID reused by a different assignment, **when** an old key release or delayed edit arrives, **then** it cannot affect the new assignment. Undo restores order, associations, enabled state and future targeting without retriggering previous attacks.

### User Story 4 - Change a Track's own instrument (Priority: P3)

A composer gives a Track a new voice while other Tracks continue following Score or playing Clips.

**Why this priority** Track instruments have independent ownership and can override a note's original target.

**Independent test** On a Track containing assignable notes, explicitly targeted notes and audio, create, apply a body edit, replace and clear the Track instrument. Repeat from its detached editor.

**Acceptance scenarios**

1. **Given** a running loop, **when** a compatible Track instrument is created or replaced, **then** the next eligible attacks use it even within the current cycle. Clip phase, explicit targets, recorded audio and unrelated Tracks remain unchanged.
2. **Given** a valid original target, **when** the Track instrument is cleared, **then** later assignable notes revert to that target. If the original target cannot be resolved, show the affected notes and retain the last safe sound until corrected.
3. **Given** a queued launch or Return to Score and an edit on the same beat, **when** both succeed, **then** the incoming attack uses the confirmed definition exactly once. A Track removed and recreated at the same position cannot inherit pending work.

### Edge Cases

- Paused transport, looping across a boundary, Stop during Apply, Audio Off, saving under a new name, device loss and project replacement must leave no stray sound or stale success.
- A long release or an indefinitely held note can outlive multiple replacements. When resources run out, explain how to recover and keep the accepted performance intact.
- Instruments sharing helpers, changing global resources, scheduling other notes, or depending on their execution order may need a fresh audio session. Never silently change a legacy project's timing to make a live edit possible.

## Requirements

### Functional Requirements

- **FR-001** Track each assignment's authored and accepted version and distinguish audio off, inactive, current, edited, preparing, failed and requiring a different session. Put a refresh icon on the right of the Instrument Editor and Comments row. Show the shortcut in its tooltip and failures in a toast with access to Output. Keep the editing area free of status and restart instructions.
- **FR-002** Provide accessible **Apply to Audio** and a discoverable, editor-scoped shortcut. Finish pending text edits first. Typing, blur, selection, Save, unrelated edits and launch requests must never apply draft source. Preserve existing live parameter controls and Blue Live shortcuts.
- **FR-003** Reconcile complete structural edits automatically. An unrelated draft stays unapplied. A structural edit that would require installing that draft must identify the dependency and wait for explicit Apply. Disabling or removing a draft owner may withdraw its last sounding version directly.
- **FR-004** Support genuine live creation, reading, redefinition, replacement, enable/disable, deletion and renumbering for eligible numbered Generic Instruments and equivalent Track actions, including independent imported copies. Prove examples with project mixing on and off. State restrictions before promising a live result.
- **FR-005** Make one coherent change at the first available audio boundary after successful preparation. Resolve coincident notes against that change. Preserve existing launch timing, source selection, loop position, automation, send and effects state. A user can continue playing throughout preparation.
- **FR-006** Preserve the original sound, note fields, timing, order, routing and release of each existing voice. Respect ties within one definition wherever already supported. Distinguish identical note identifiers across versions. Existing transport and source stops still release their own voices.
- **FR-007** On retirement or renumbering, recheck future notes and queued actions against their intended targets. Withdraw invalid launches visibly, preserve unaffected actions and prevent reassignment by accident. Preserve written IDs and existing Track override rules.
- **FR-008** Keep one authoritative project edit per existing history gesture. Apply, feedback and retries add no project edits. Undo/Redo of draft-only typing stays silent. Traversing an applied edit or a structural action automatically reconciles the corresponding accepted sound, even if preparation was outstanding.
- **FR-009** Work in Render on Play and Always On, during supported Score-only, Clips-only and mixed playback. Editing while audio is off opens no device. Fresh audio preparation uses the saved or current authored project, including unapplied text, with normal startup diagnostics. A parked session retains the last accepted sound.
- **FR-010** Protect playback on conflicts, unsupported features, preparation failures, supersession and exhaustion. Reject stale results. Release unused resources when safe. Distinguish a refused edit from loss of the audio device or an actual performance failure.
- **FR-011** Preserve ordinary project rendering. For each supported performed history reproduce the entire sound exactly in one standalone disk render, including previous versions still sounding and all tails. Preserve original timing in legacy projects. Require reopening audio where equivalence cannot be guaranteed.
- **FR-012** Keep existing project and library compatibility, existing setup for older engines, independent Blue Live workflows, offline rendering and editing of unavailable instrument types. Unsupported live editing must leave ordinary playback available.

### Existing Behavior & Data Compatibility

**Reference behavior.** Java Blue's Arrangement and InstrumentAssignment at `3ca3f40579c48a023299a68130d8ab6b9e950974` and Blue's current [Orchestra manual](../../docs/manual/orchestra.qmd) define authored IDs, enabled state and instrument contents. Changing an ID does not rewrite arbitrary score text.

**Compatibility and migration.** Keep project, standalone instrument, clipboard, Library and BlueShare formats, documented defaults, validation and safe load/save behavior. Failed imports are atomic. No new persistent data or migrations. The intentional extension is the ability to hear supported edits during desktop playback.

**State ownership and history.** The project owns authored instruments, order, Track assignments and mixer associations. Project history restores all of these, independent copies, references and modified status. A running performance owns transient sound versions and notes. Saving never substitutes the sounding version for the composer's edits. Closing the project discards performance state.

### Key Entities

- **Instrument owner** — one Arrangement assignment or one Track, independent of its current ID, position or displayed name.
- **Definition** — the sound belonging to an owner at a particular edit. The project, the next note and a held note may each refer to different definitions.
- **Applied change** — the confirmed moment a set of targets and definitions becomes available to new notes.
- **Voice** — one note from onset through its final release, associated with its original definition.

## Success Criteria

### Measurable Outcomes

- **SC-001** In each supported playback combination, every test attack uses the expected sound. Zero early switches, missing or duplicate eligible attacks, wrong releases, clock restarts or changes to unaffected Tracks across 100 consecutive edits and reversals.
- **SC-002** Every channel of each deterministic performance matches a single independently rendered file sample for sample from the first frame through the final tail. Deliberately changing the switch time or a note's identity produces a detectable difference.
- **SC-003** Each of the four stories can be completed with the keyboard in both audio modes. Every tested edit, Undo, Redo and reopen restores the expected document and modified status. All failed and superseded attempts leave the last valid sound available until deliberately changed.
- **SC-004** On controlled packaged macOS, Windows and Linux systems, eight measured passes per profile at 44.1 and 48 kHz, with 512-frame buffers and the smallest supported test buffer, meet every device deadline with zero missing, duplicated or inserted buffers. Compare matched runs with and without edits after one warmup, retaining cold starts separately. Include two sounding sources, 48 effects, a held release and a repeating Clip. Preserve the existing shared playback and mixer budgets.

## Assumptions

- The required live subset covers Generic and BlueSynthBuilder bodies with unchanged startup dependencies, numeric Orchestra addresses, supported Track routing and existing shared playback eligibility. Named IDs, generated instruments, dependency changes and whole-score playback outside that subset keep their existing workflows with clear fallback. Live editing arbitrary global code is outside this release.
- A held note in the shared playback stories is a long, still-sounding note. Existing restrictions on tied and indefinite Score and Clip events remain. Test overlapping identical note identifiers and long release tails without expanding accepted score syntax.
- Recording into Score and bins belongs to 3.1.0. Blue Live consolidation, new monitoring, general mixer rewiring and recording a user's performance are separate work. The performed comparison is a verification tool.

[Structural verification](quickstart.md#structural-verification) records the implementation evidence for SC-001 through SC-004. Remaining desktop and device checks are tracked by the [stable 3.0.0 checklist](../../docs/desktop-audio-qualification.md).
