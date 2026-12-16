# Feature Specification: Shared Project Audio for Blue Live and Piano Roll audition

**Feature Branch** `codex/clip-launcher` · **Spec** 133
**Created** 2026-12-14 · **Status** Draft
**Input** Use the Project Audio power button for Blue Live. Hear Piano Roll gestures when audio is ready. Send Evaluate Code directly to Csound. Retire separate Live startup options.

## User Scenarios & Testing

### User Story 1 - Play Blue Live with one power button (Priority: P1)

A performer opens an older project without Tracks, turns on Project Audio and plays a saved Live set. In another project they layer a cell over a playing Score and Clips without losing the beat, effects or routing.

**Why this priority** A second start or device handover interrupts a performance. This is the first usable increment.

**Independent Test** Use an existing Live set with the transport stopped and a second project with a running Score and a looping Clip. Repeat in both audio modes.

**Acceptance Scenarios**

1. **Given** Render on Play and a cold project, **when** the performer switches Power on, **then** audio becomes ready without playing the timeline. Selecting a cell and pressing Trigger Selected sounds only that cell. Trigger plays the enabled set with its normal timing. Old Live command settings have no controls or audible effect and survive save and reopen.
2. **Given** an active Score and Clip, **when** a cell sounds over the same instrument, **then** the playhead, Track sources, instrument sound and mixer tails continue. Stopping that Clip or returning to Score leaves the Live part alone.
3. **Given** explicit Power on or Always On, **when** transport stops, **then** Live remains playable. **Given** automatic Render on Play alone, **when** the final active use finishes, **then** the device is released. Power off ends all uses.
4. **Given** an unavailable instrument or failed member of a set, **when** triggered, **then** none of that batch starts and the performer can correct it and retry without disturbing other music.
5. **Given** a project such as `demo2026/01.blue` with an on-load JavaScript definition and several generated phrases, **when** I press Power, Play, Stop and Play again, **then** the same audio session plays the generated Score and accepts Live input. Soloing a Piano Roll retains on-load definitions and respects the selected render start.
6. **Given** a scripted Score such as `rhythmic/01.blue` with fixed BlueSynthBuilder effects, **when** I press Play, keep Power on and add a Piano Roll and notes ahead of the playhead, **then** those notes sound on that pass. Stop leaves the same session available for editing and Play from the roll's start. Each generated effect starts once.

### User Story 2 - Perform and recover while editing (Priority: P1)

A performer combines Repeat, hardware MIDI, the Virtual Keyboard and applied instrument or mixer changes. They can stop one input or recover from a stuck note.

**Why this priority** These inputs must stay playable and independent throughout a set.

**Independent Test** Hold one pitch on two inputs, repeat an enabled cell, change focus and routing, then release each input, use All Notes Off and switch projects.

**Acceptance Scenarios**

1. **Given** a focused Track or Orchestra instrument, **when** focus, assignment or definition changes during a held note, **then** its release reaches the original voice and later notes follow the current routing. Direct Channel keeps the existing assignment order.
2. **Given** Repeat in progress, **when** tempo, interval or enabled set changes, **then** the next scheduled batch follows current settings once. Disabling Repeat prevents future batches. Empty sets remain silent.
3. **Given** simultaneous inputs, **when** a device disconnects or a window closes, **then** only its owned notes release. All Notes Off cancels pending performance input, disarms Repeat and releases live notes without stopping the timeline or erasing its future events.
4. **Given** pending work, **when** Power is turned off, the device changes, the project is replaced or audio fails, **then** no old request or release affects a new performance. A failed start has a visible reason and a retry path.

### User Story 3 - Evaluate code in the running project (Priority: P1)

A composer uses the existing evaluation shortcut in Live Code, Global Orchestra and Global Score while music plays.

**Why this priority** Live coding must reach the performance the composer hears.

**Independent Test** Submit valid orchestra text, a score event and invalid text while parked and while Score and Clips run. Check the result and the saved project.

**Acceptance Scenarios**

1. **Given** ready audio, **when** the composer evaluates a selection or the usual line or block, **then** Blue sends it once to the running Csound in the editor's language, including while Score or Clips play. Blue asks for no confirmation and imposes no language or playback restrictions.
2. **Given** a Csound error, **when** evaluation returns, **then** the composer sees the actual diagnostic once and can inspect it in Output. Blue neither retries automatically nor promises to reverse effects of arbitrary code.
3. **Given** no ready audio, **when** evaluation is requested, **then** the composer learns how to enable audio. The text never runs later without a fresh command.

### User Story 4 - Hear a Piano Roll pitch while editing (Priority: P2)

A composer checks a sound by pressing the pitch keyboard or a note, drawing a note, and dragging through pitches while the transport is stopped or running.

**Why this priority** The composer should hear the actual project instrument as they edit.

**Independent Test** Use a tuned roll with a custom note template and an unrelated focused instrument. Perform each gesture, cancel one drag, and repeat with audio off.

**Acceptance Scenarios**

1. **Given** ready audio, **when** pressing a key, pressing a note body or beginning a draw, **then** the pitch sounds immediately through the roll's intended instrument and mix. Pressing an already selected note also sounds each selected note whose time span overlaps the grabbed note for a positive duration. Use the original note spans. Exclude touching endpoints, indirect overlaps and unselected notes. An unselected note, a pitch key or a new draw sounds alone. No playhead movement or selection of a different MIDI target is required.
2. **Given** an active gesture, **when** the pointer crosses into another pitch, **then** the previous preview releases and the new pitch sounds once. Movement within the row, horizontal drag, resize, hover, marquee and scrolling cause no extra attacks. A group drag keeps the preview membership from pointer down and transposes it by the same clamped pitch change as the edit. The edit still moves the full selection.
3. **Given** an active preview, **when** the gesture ends or is cancelled, focus or capture is lost, or the editor closes, **then** the preview releases. Cancelling restores the edit. Completing a draw or move creates just its usual undoable change.
4. **Given** cold, preparing or unavailable audio, **when** editing, **then** editing works silently without powering up or replaying gestures later. A bad target during a ready session leaves the edit usable and identifies the problem without repeated alerts.

### Edge Cases

- Press Power during preparation, race a Play request with Trigger, switch modes during a held note, and turn Power off before the start finishes.
- Match the same pitch across Score, Clips, Live, keyboard and preview. Include a very short tap, release before acknowledgement, cancellation during note generation and rapid pitch reversals.
- Cover a disabled instrument, a named instrument, an unapplied edit, a failed mixer update, an unsupported older engine and a project requiring ordinary Score playback.
- Preserve explicit whole-object audition and offline rendering. Neither a silent editor gesture nor an incompatible join may evict a healthy performance.

## Requirements

### Functional Requirements

- **FR-001** One Project Audio power control and readiness indication govern the active project's realtime Score, Clips, Blue Live, MIDI and Piano Roll. Remove independent Live start, stop and recompile controls. Retain the panel, trigger shortcuts, All Notes Off, Apply to Audio and project audio settings.
- **FR-002** Explicit Power on keeps audio ready until Off or project teardown even in Render on Play. Ordinary opening in that mode stays cold. Automatic Play or Launch releases audio after the last use. Always On prepares on open. Explicit Off overrides automatic warmup until a fresh explicit start. Changing preferences must not steal active uses.
- **FR-003** Support zero-Track Live projects and shared playback. Initialize project globals, tables, effects and always-on sources once per audio start. Do not start timeline music, fire cells or resume saved Repeat solely because audio becomes ready. Keep Live independent of Clip quantization, Track ownership, loop boundaries and Return to Score.
- **FR-004** Preserve selected and enabled triggers, saved sets, SoundObject generation, Note Processors, Tempo and Repeat. Admit a whole prepared batch or none. Errors inside sounding instruments remain Csound performance errors. Repeat uses its beat interval at Live tempo and skips missed periods without catch-up bursts. Explicit Repeat activation starts scheduling. A saved Repeat setting alone never keeps audio open.
- **FR-005** Preserve Focused Target and Direct Channel, velocity and note-off semantics. Separate input lifetimes through overlapping pitches, held notes, disconnects and instrument changes. Live and preview use the currently sounding definitions and mix. Successful Apply affects future notes.
- **FR-006** Transport Stop ends sequenced playback. Stop All Clips affects Clips only. All Notes Off releases Blue-managed performance inputs including previews and cancels their pending starts. Power off ends the entire realtime session. Cleanup must be idempotent across stale completions, window, project, engine and device changes.
- **FR-007** Submit explicit Evaluate Code text directly to the running Csound in every ready transport state. Keep editor extraction and orchestra versus score semantics. No opcode, dependency, schedule, instrument number or content screening. Csound determines validity and consequences. Report failures without silently changing engines, restarting or replaying text.
- **FR-008** Use the project's regular realtime options. Remove Live Command Line, Enabled and Override controls and ignore their saved values silently. Keep those values on save. Neither opening a project nor starting audio evaluates saved Live Code.
- **FR-009** Preview on the four gestures in Story 4 only when already ready. Use the edited roll's scale, pitch generation, transposition, applicable template, instrument assignment and note fields. Keys and new notes use creation defaults. Preview each raw note before whole-list processing. A vertical sweep during drawing auditions pitches without changing the original drawn pitch. Existing notes use individual values. Respect Track context and project routing irrespective of MIDI focus.
- **FR-010** Start the audition at the gesture, bypassing timeline placement and launch quantization. Release on pitch change or gesture end, allowing normal release tails. Keep at most one held batch per gesture. Start its notes together or reject the entire preview with one diagnostic. Apply each note's own fields, template and routing. Release the batch together and discard superseded starts. A release must never cut an unrelated voice.
- **FR-011** Keep normal editing, keyboard operation, focus, undo and save behavior. Make Power state, trigger availability and errors accessible in supported windows. Report one actionable reason for unavailable explicit commands. No repeated preview messages during a drag.
- **FR-012** Preserve existing Score, Clips and disk output for unchanged authored material. For deterministic musical inputs compare the same notes, timings, definitions and routing against an independent single disk render. Transient performance, arbitrary evaluated changes and preview gestures never enter normal exports.
- **FR-013** If a project or engine cannot accept a particular shared input, preserve ordinary playback and other working inputs, describe the missing capability and offer retry after correction. Never start a second realtime engine or silently interrupt playback to satisfy a request.
- **FR-014** Prepare finite numeric events from JavaScript, JMask, PatternObject and TrackerObject placements before shared playback. Comments are silent. Initialize JavaScript for enabled Arrangement and Track instruments even without a scripted placement. Instruments and phrases share the project's authored on-load definitions. Preserve normal generation order, processors, timing, mute/solo and Track routing. Allow a Piano Roll pickup before local beat zero when the final timeline onset is nonnegative. Never rewrite source objects or store generated notes in the project.
- **FR-015** Reuse prepared events and generated instrument bodies through transport starts, seeks and loops. A new Score revision can regenerate the full timeline. Accept only complete revisions with supported targets, fields, timing and resources. Cancel obsolete requests before starting further media preparation or script generation. A failed or superseded revision must leave the sounding revision intact. Preserve established compatibility paths for unsupported material.

### Existing Behavior & Data Compatibility

- **Reference Behavior** Java Blue Live cells, saved sets, tempo, MIDI targeting and Piano Roll note generation establish musical meaning. Keep existing Blue 3 Trigger and Repeat timing, input preferences and Score/Clips handoff.
- **Compatibility Requirements** Load and save current and historical Live data including trigger metadata, overrides, code, references and sparse sets. Preserve roll tuning, templates and fields across project and standalone copies. Existing rejection and safe-save rules still apply to unexpected input.
- **Migration Boundaries** No new stored fields, preferences, migrations or library formats. Keep legacy Live options readable even though playback ignores them.
- **Intentional Divergences** One powered performance replaces separate Live startup. Direct evaluation during playback and automatic sounding previews are Blue 3 additions. Explicit Power can hold a cold-mode project open without changing the preference. The standard project sound applies during shared playback. Projects that depend on the built-in BLUE_LIVE macros keep those macros in dedicated Live-only preparation.
- **State Ownership** The composition owns authored cells, Repeat settings, code and notes. The application owns audio preferences. Current project audio owns readiness, active repeats and sounding inputs. Each editor owns its disposable gestures.
- **Undo/Redo Impact** Playing, evaluating, powering and previewing create no history or dirty state. Existing authored edits, including changing code, retain their semantic labels. Undo and Redo restore notes, fields, sets, references, dirty state and the appropriate future sound without replaying previews.

### Key Entities

- **Project Audio session** The active project's single realtime performance, its readiness, automatic or explicit use and sounding mix.
- **Live performance** Selected cell or enabled set, timing, input source and notes belonging to that performance.
- **Evaluation** A deliberate, one-time submission from a code editor and its result.
- **Piano Roll audition** One editor gesture, the grabbed pitch, directly overlapping selected notes and one owned batch of preview voices.

## Success Criteria

### Measurable Outcomes

- **SC-001** In both modes, complete the zero-Track set and layered performance scenarios with one audio start each, zero unrequested restarts, duplicate events, missed authored notes or changes to Clip ownership.
- **SC-002** Over 32 repeat intervals and 100 overlapping input and cancellation cycles per mode, every expected batch is heard once, no unrelated notes are cut and no held notes or delayed attacks remain after cleanup.
- **SC-003** In each of the three editors, parked, Score-only, Clips-only and combined playback each accept valid submissions and return Csound errors for invalid submissions. Every explicit request gets one outcome.
- **SC-004** All four audition gestures produce the expected pitch and timbre for frequency, pitch-class and MIDI rolls. A selected chord starts, changes pitch and releases together. A selected melody contributes only direct overlaps with the grabbed note. Ten same-row moves add zero attacks. With power off every gesture starts zero audio sessions.
- **SC-005** Deterministic reference performances at 44.1 and 48 kHz match the corresponding single disk render over the same sample interval including releases. Unchanged exports, saved content and history show zero performance changes. Other supported rates remain available.
- **SC-006** A musician can find Power, trigger a set, hear a drawn note, stop Live input and recover from an invalid evaluation without leaving the project or finding a second engine control. Verify keyboard and screen-reader feedback for the controls.
- **SC-007** A generated phrase that depends on on-load code matches ordinary full-range generation for deterministic inputs. Power remains silent until a trigger or Play. Verify two plays and overlapping managed input with one engine start, correct note counts and unchanged authored XML.

## Assumptions

- A deliberate Power on is how the musician requests stopped-transport playing. Inputs arriving while preparing are never queued for a surprise start. Existing Play and Launch keep their explicit start behavior.
- Evaluate Code is live coding. It can redefine or stop sounding music. A fresh audio start uses authored project state. Disk comparison covers reproducible inputs, excluding arbitrary side effects that have no authored equivalent.
- Recording, new MIDI mappings, automatic capture into Score, plugin hosting and a redesign of whole-object audition are outside this feature.
