# Feature Specification — AudioClip import and tempo sync

**Feature branch** `codex/clip-launcher` · **Spec** 126 · **Release** 3.0.0
**Created** 2026-12-04 · **Status** Complete for Blue 3.0.0. Verified on macOS, Windows and Linux. [Platform results](quickstart.md#hosted-platform-verification) · [Listening check](quickstart.md#listening-check)

A composer can stretch a recorded phrase directly on a Score Track or in a Clips bin while keeping its pitch. A recording used only on the timeline has the full editing workflow. A composer using scenes can also bring an audio file straight into a bin. Both workflows reference the original recording.

## User Scenarios & Testing

### User Story 1 — Stretch a recording directly on the Score timeline (P1)

A composer drops a four-beat bass phrase on a Score Track, opens the AudioClip, selects its useful audio and chooses **Fit to Beats**. They enter four beats or the known source tempo. **Sync to project** keeps the phrase in key and four beats long when the composer changes the fixed tempo between playback runs. This is the first deliverable because it works in projects with zero scenes.

**Independent test.** In a project with zero scenes, use only Score to fit a 120 BPM recording to four beats at 90 BPM. Start playback at the clip start and halfway through it. Render to disk and export a CSD. Compare the audible positions, pitch and end against the expected four-beat phrase.

1. **Given** an existing timeline AudioClip, **when** its owner opens the editor from Score, **then** the waveform, trim bounds, beat alignment, Original speed and Sync controls are available with the Clips panel closed.
2. **Given** the same excerpt, **when** the composer supplies its beat count or its equivalent source BPM, **then** both produce the same audible timing. Fitting the selection keeps its source boundaries. Trimming a fitted clip keeps its established speed.
3. **Given** a synced timeline item with an offset and fades, **when** playback or a render starts inside it, **then** the correct part of the recording and the correct point in its fade are heard. Reopening an exported CSD with the referenced source produces the same result.
4. **Given** an imported or legacy recording at Original speed, **when** the composer plays it at a different project tempo, **then** its recorded pitch and playback rate are retained. Undoing a fit restores its preceding timing, source and fade settings.

### User Story 2 — Import a recording directly into a Clips bin (P1)

A composer building a scene can drop a file into a Track’s bin or choose it from the bin menu. The new One-shot opens for editing and can play at Original speed. This removes the need to create and copy a temporary timeline item.

**Independent test.** In an otherwise empty scene, import the same readable recording by OS drop, Blue File Manager drop and keyboard-accessible file picker. Test an empty bin, a Stop marker and an occupied bin. Check successful replacement, cancellation, Undo and Redo.

1. **Given** one supported mono or stereo recording, **when** it is imported, **then** the bin holds an independently editable AudioClip referencing that file, and its Track’s Score timeline gains zero items.
2. **Given** a Stop or an existing clip, **when** a valid import completes, **then** one labeled undo restores the exact previous occupant. Cancelling, supplying multiple files or choosing unreadable media leaves the bin and history intact. A file that becomes ready after the destination changed cannot replace the new occupant.
3. **Given** a clip-owned recording, **when** its editor is opened in a docked or detached Clips panel, **then** the same waveform, trim, beat and speed controls available on the timeline edit that bin’s copy.

### User Story 3 — Perform and arrange synced audio consistently (P2)

A scene combines a one-bar drum loop, four bars of bass and a short one-shot. The composer can switch into the middle of a synced clip, place the scene into Score and continue editing the copies on the timeline.

**Independent test.** Use an authored scene with a distinct sound on each beat, launch it in each of the three entry modes, and place a full cycle and a partial cycle in Score. Compare with direct timeline playback at the same tempo. Copy a fitted timeline clip back into a bin, edit the copy, undo and reopen.

1. **Given** clips of independent lengths, **when** they launch together, **then** the drums repeat four times under the bass, and the one-shot ends once. Launch quantization controls the start boundary independently of stretch.
2. **Given** an entry partway through a clip, **when** launched with Legato from Clip or Legato from Project, **then** the first audible source position matches that musical beat. A One-shot finishes the remaining span once. A Loop wraps to its own start.
3. **Given** a running Loop, **when** timing is edited, undone or redone, **then** its current pass completes and the latest ready edit takes effect at a wrap. A rejected or late preparation preserves the accepted audio. An already launched One-shot finishes its captured pass.
4. **Given** scene placement or Score-to-Clips copy, **when** the operation succeeds, **then** the copy retains its source, timing and fades. A partial zero-fade synced prefix plays at the same stretch rate. A cut whose fades cannot be preserved blocks the whole placement with the affected clip and a remedy.

### Edge Cases

- Invalid or empty ranges, nonfinite or nonpositive beat counts or BPM, overrunning the source, and overlapping fades are diagnosed before applying a timing edit.
- A project can reopen with missing media. The saved timing remains editable as project data and relinking the original file restores playback. A shorter replacement that cannot supply the excerpt is identified before playing it.
- A tempo change outside an audible synced timeline span can coexist with that span. A tempo step or ramp inside it requires a diagnostic for the affected clip. Clips retains its existing fixed-tempo project requirement. A bin that is never placed in Score cannot block a Score render.
- A cancelled preview, outdated file probe, removed Track, deleted scene, closed project or stopped performance cannot publish stale content or start a late voice.

## Requirements

### Functional Requirements

- **FR-001** Offer the full AudioClip editing workflow on a Score Track with zero scenes, including a discoverable **Fit to Beats** action directly on the timeline selection and a keyboard-operable numerical equivalent. Authoring and saving remain available with the engine stopped.
- **FR-002** Import one supported audio file into an addressed bin from the OS, Blue File Manager or a picker. Use the existing project media placement policy, probe the actual file, and create a native-speed One-shot. Handle replacement, cancellation, stale destinations and failure atomically.
- **FR-003** Present one editing workflow in both owners. Display the waveform in source time alongside musical beats. Allow selection of a non-destructive excerpt and marking its first downbeat. For this release **Set Start to Downbeat** makes the marked point the excerpt’s start and beat one. Choosing an earlier start includes the lead-in and counts beats from that point.
- **FR-004** Offer Original, pitch-preserving Sync and tape-style Re-Pitch. Sync and Re-Pitch follow the project's fixed effective tempo. Re-Pitch changes pitch with playback speed. Fit accepts either the selected source span’s beat count or its source BPM. Changing the fixed project BPM between runs re-evaluates synced playback. Changing a bin’s One-shot/Loop or launch setting leaves the clip’s stretch rate intact.
- **FR-005** Distinguish fitting from trimming. A fit keeps the selected source span and changes its musical length. An ordinary edge trim keeps the playback rate and the source material under the surviving beats. Show the resulting audible waveform, duration and fade positions in both owners.
- **FR-006** Respect each clip’s source offset, selected bounds, source channel arrangement, Track routing and fades at its stretched playback positions. Seeking, starting a render partway through and legato entry must address the same point in the source and envelope. The underlying file is read-only for these edits.
- **FR-007** Support synced timeline material in standard Score playback, disk renders and standalone exported CSDs using the original media. A CSD can be run with Blue closed. A synced bin alone adds no material or media dependency to these Score outputs.
- **FR-008** Support synced mono and stereo audio under the existing Clips transport profile and its Trigger from Start and two Legato modes. Changes to prepared audio follow US3’s wrap, rejection, stop and One-shot rules.
- **FR-009** For timeline playback/render/export evaluate the effective tempo over each audible synced interval. Accept a constant positive tempo there, including a seek into such a span. Identify an affected clip and the Original speed remedy before starting an unsupported run or writing an incomplete output. Keep existing native-speed tempo-map behavior.
- **FR-010** Preserve source identity and independent edit ownership through duplicate, Score-to-Clips copy, supported clipboard transfers, scene placement and save/reopen. Qualify full copies and the zero-fade partial prefix. Reject an unrepresentable cut before any insertion.
- **FR-011** Give each import/replacement, timing or trim edit and placement one semantic undo step. Undo/Redo restore canonical identities, occupant, references, timing, project dirty state and the playback state specified for that owner. Opening an editor, playing, previewing or cancelling creates zero history entries.
- **FR-012** Load existing AudioClips and migrated Audio Layers at Original speed with their prior offsets, typed timing, fades, file repetition and references. Reopening with unavailable media preserves the authored project data. Invalid new timing data must fail atomically with an actionable diagnostic.
- **FR-013** Qualify output with percussive, pitched and stereo material. Both channels keep their relative timing and level, and a phase-aligned loop can repeat without accumulated drift or a new boundary click. Qualify supported output before advertising sync on that path.

- **FR-014** In both AudioClip owners, provide non-destructive gain, Normalize, transpose, detune, Reverse, Invert Polarity and Channel Mode. Normalize measures the verified source frames within the current excerpt and the selected source-channel mix. A silent selection records no edit. Pitch and Detune work independently of musical duration in Original and Sync. Re-Pitch follows the tempo ratio and retains the controls' stored values for a later mode switch. Reverse plays the selected passage backwards, with fade positions, timeline trims and partial placement matching audible source order. Existing unbounded files retain native repetition and end-of-file behavior with processing enabled. Save/reopen and copies retain the processing settings, and each completed edit is one undoable step.

### Existing Behavior & Data Compatibility

The reference for legacy load/save is Java Blue’s `AudioClip`, `AudioLayer` and `AudioLayerGroup` at revision `3ca3f40579c48a023299a68130d8ab6b9e950974`. Current Blue preserves those AudioClips through the Audio Layer to Track migration. Native readers, historical duration encodings and old files without sync data keep their established meaning. Explicit excerpt/tempo settings are a Blue 3.0.0 extension and require a supporting Blue version for lossless editing. Blue 3.0.0 also stores optional per-clip processing for AudioClips on Score and in Clips. The existing Java SoundObject named AudioFile and legacy Blue Live keep their respective workflows. [Track foundation](../066-track-layer-foundation/spec.md) · [Clips authoring and playback](../125-clips-scene-authoring/spec.md)

The project owns the AudioClip and its optional musical timing. Each timeline or bin copy owns its edits and shares only the intended source file. Selection, in-progress edits, waveforms and prepared playback are disposable. All durable edits use project undo/redo. Old projects need no conversion to start playing. Class-local timing is validated wherever an AudioClip is read. The existing project migration owns conversion of legacy Audio Layers.

### Key Entities

- **AudioClip** — a Track recording in the Score or a Clips bin, with an independently editable source reference, timing and fades.
- **Source excerpt** — a half-open range of recorded audio with an identifiable starting downbeat for uniform sync.
- **Musical fit** — the relation between source elapsed time and local musical beats for one steady-tempo excerpt.
- **Bin** — a Track and scene destination whose launch mode, queue and playback phase remain independent of the source tempo.

## Success Criteria

### Measurable Outcomes

- **SC-001** Using only Score in a zero-scene project, a composer fits four recorded beats at 120 BPM to four beats at 90 BPM. Standard playback, disk render and separately run exported CSD end at 2.667 seconds within 2 ms of the expected boundary. A sustained 440 Hz reference stays within 10 cents. Changing the project to 150 BPM yields 1.600 seconds under the same tolerances.
- **SC-002** Each of the three import entry points creates exactly one playable bin, zero timeline items and one undo step. For empty, Stop and occupied destinations, commit → undo → redo restores identities, file references and saved/dirty status. Failed and cancelled imports create zero edits.
- **SC-003** For asymmetric stereo and offset fixtures, direct Score, Clips and the placed Score copy agree on channel order and on the source beat at start, halfway and wrap. Over 32 passes the final musical boundary is within 2 ms of its expected position.
- **SC-004** Whole and partial-placement fixtures produce the expected independent items and source spans. A zero-fade two-beat prefix of a fitted four-beat phrase takes exactly two project beats at the original fit rate. An unrepresentable partial cut inserts zero items.
- **SC-005** Save/reopen, relink, duplicate and undo/redo retain the authored excerpt and fit in both owners. Historical fixtures open and replay at Original speed. Every tested malformed timing extension, stale preview or unsupported active tempo interval yields the specified diagnostic with zero partial changes.
- **SC-006** In either workbench host, a keyboard user can fit a selected timeline clip or use a bin’s picker to import and fit one, then undo. A constant-tone loop authored with continuous boundary phase passes the seam check, and reference drums and stereo pass the documented listening and channel comparisons.

## Assumptions

- One file and one uniformly timed excerpt per AudioClip. The first downbeat can be chosen manually. Independent pickup/loop markers, per-hit warping, automatic tempo detection, tempo ramps within synced material are later work.
- Existing native file looping remains available. Microphone recording, simultaneous Score/Clips takeover, Return to Score and recording a performance are separate features. File-backed timeline projects can continue to use standard Score playback.
