# Feature Specification — Clips panel and scene authoring

**Feature branch** `codex/clip-launcher` · **Spec** 125 · **Release** 3.0.0

**Created** 2026-12-03 · **Status** Closed for Blue 3.0.0 on 2026-12-04

A composer can create SoundObjects in **Clips**, launch individual clips or whole scenes on a shared musical grid through Runtime Score, and turn a scene into editable Score material. A scene can contain a one-bar drum loop, a four-bar bass phrase and a one-shot cymbal. Each keeps its own length. Choosing a span controls only how much to write into Score. All authoring works with the audio engine stopped.

## Closure

All 86 tasks are complete, covering 22 functional requirements and nine success criteria. The default switch starts the incoming clip at its beginning on the next bar. A project can change the switch boundary and the clip entry position independently. In the bar-three acceptance test, the three launch modes played bars one, two and three of the same recording. [Task record](tasks.md) · [Verification](quickstart.md#closure-verification) · [PR 817](https://github.com/kunstmusik/blue/pull/817)

Clips use stock Csound at a fixed tempo and follow the project’s audio settings within engine and device capabilities. [Shared playback](../129-shared-score-clips-playback/contracts/engine.md) adds simultaneous Score and Clips playback and Return to Score. Recording remains separate. [Playback contract](contracts/authoring-and-placement.md)

## User Scenarios & Testing

### User Story 1 — Author and reopen scenes (P1)

A composer opens Clips alongside Score and Blue Live, adds a scene called “Verse,” and organizes rows against the project's existing Tracks. This is the first useful increment because it gives projects a persistent place to arrange scene intentions.

**Independent test.** Open a legacy project with no Tracks, explicitly add a Track, create two scenes, set a Stop, reorder the scenes and reopen the file. Repeat with two Track groups containing identically named Tracks.

1. **Given** a project containing only SoundObject or Pattern layers, **when** Clips opens, **then** it offers **Add Track Layer** and the project stays clean. Using the action creates one usable Track through the normal Score workflow.
2. **Given** two Track groups and other layer types, **when** the composer opens Clips, **then** the columns follow Score group and Track order. Renaming or moving a Track keeps its cells associated with that Track.
3. **Given** an empty bin, **when** the composer activates its leading Stop control, **then** the square fills to mark a Stop on that Track for that scene. Activating the control again clears the marker. A click on the bin body moves focus without editing the marker. The focused bin's context menu offers the same Stop action. Duplicating, renaming, recoloring and reordering a scene preserve each row's identity and authored markers.
4. **Given** a populated Track or group, **when** the composer removes it in Score, **then** its columns and cells disappear together. Undo restores their identities, positions and contents. Scenes survive removal of the last Track.
5. **Given** a saved workbench layout, **when** the composer opens Clips via the Window menu, navigates it by keyboard or detaches it, **then** they can perform the same authoring actions. Moving focus between panels creates no project edit.

### User Story 2 — Build a scene from Score and Blue Live (P2)

A composer uses **Copy to Clips** on a Score item or on one Blue Live object. This gives a scene real material while preserving its source, references and established routing.

**Independent test.** Build a row from a PianoRoll, a file-backed AudioClip and a compatible Blue Live object. Change a copy's name, color and mode, duplicate it to another scene on its Track, clear the original cell, then undo and reopen. Check both source panels and the ordinary clipboard.

1. **Given** one supported Score item on a Track, **when** the composer copies it to a scene, **then** its independent clip starts at its own beginning, retains its duration and contents, and occupies that same Track's column. The source stays in place.
2. **Given** a Blue Live Set with several members, **when** the composer copies one populated Live Space cell, **then** they explicitly choose a destination Track and scene. Set membership, enabled objects, selection, triggering and the Blue Live performance session keep their preceding values.
3. **Given** a populated destination or an explicit Stop, **when** a user requests replacement, **then** the chosen bin is replaced immediately in one history operation. Undo restores the previous clip or Stop marker, and Redo restores the same new clip. A duplicate has an independent name, color, mode and editable payload, sharing its audio file or intentional project-library link.
4. **Given** an incompatible source, an unresolved library reference or a stale destination, **when** the composer requests a copy, **then** Blue identifies the reason, leaves the project intact and offers a valid choice where available. A stopped engine or an unassigned Track instrument permits authoring.
5. **Given** an empty bin with or without a Stop marker, **when** the composer double-clicks its body or presses Enter while it has focus, **then** Blue creates a PianoRoll and opens its usual editor. Right-click opens the SoundObject chooser for that bin. Choosing a type creates one clip. Dismissing the chooser preserves the previous bin and history. Undo restores the exact previous bin in one step.
6. **Given** an occupied bin, **when** the composer selects its body or opens the object's editor, **then** the selection addresses that clip by identity. Editing it, then undoing and redoing the edit, updates the clip and preserves its independent Score or Blue Live source.

### User Story 3 — Place a clip or a finite scene pass in Score (P3)

A composer previews editable Score placements at the playhead. This completes the path from alternative arrangements to timeline composition.

**Independent test.** Use a four-bar scene with a one-bar drum clip set to Loop, a four-bar bass clip and a one-shot cymbal. At bar five preview four drums, one bass and one cymbal, confirm, and undo the entire placement in one step.

1. **Given** clips with different lengths, **when** the composer previews a scene, **then** the proposed length defaults to its longest clip, is editable for this placement, and is shown alongside the insertion point, Track names, repetitions, partial tails and conflicts. A single-slot placement defaults to one full clip.
2. **Given** a short One-shot and a short Loop, **when** placing into a longer span, **then** One-shot contributes one placement and Loop repeats from its own start. Audio-file looping and repeats authored inside a SoundObject retain their existing meaning inside each placement.
3. **Given** a span ending partway through an item, **when** its editable prefix can be represented faithfully, **then** preview reports the partial placement. For a type or setting without a faithful trim, preview identifies the Track, clip and cut and lets the user change the span. It never silently scales the object, drops a tail or commits a subset.
4. **Given** an existing Score object exactly touching a proposed interval, **when** committing, **then** the placement succeeds. Any positive overlap on a participating Track blocks the whole action. Gaps after one-shots, other Tracks, Stop and Keep Playing cells leave existing Score material alone.
5. **Given** a preview, **when** the playhead advances, **then** confirmation uses the displayed insertion point. If the project changes, a new preview is required. Cancel, repeated confirmation and project replacement produce no extra placements.

### Edge cases

- Launch a PianoRoll on a Track with a BlueSynthBuilder filter controlled by a named knob. The clip plays the same compiled instrument and mixer route as a Track note. An unresolved widget reference reaches the usual Csound compiler diagnostic. Two clips or a clip and an ordinary note can share the exact same numeric target and still stop independently.
- Launch a PianoRoll on a Track with a GenericInstrument that generates a `vco2` signal, applies a `linen` envelope using p3 and sends stereo output through `blueMixerOut`. The note sounds through the Track mixer for its authored duration and the one-shot completes at the end of the clip.
- Launch Verse with drums and bass, then Fill with new bass and an empty drum bin. The drums continue at their existing phase. Launch Break with a drum Stop marker and an empty bass bin. Only the drums stop. Stop a clip manually while another Track plays the same instrument. The other Track keeps its voices. A one-shot clears its playing indicator at natural completion.
- An unavailable device, incompatible engine or ineligible member of a scene produces a launch diagnostic. The preceding scene continues if preparation or admission fails. Opening a chooser, toggling a Stop marker or double-clicking an editor leaves audio alone.

- Distinguish an empty scene, a scene containing only Stop and Keep Playing, and an unavailable target. Preview explains why there is nothing to place. Empty scenes can still be named and saved.
- Duplicate Track names across groups, missing media, missing instrument assignments and moved Score items have distinct outcomes. A file path and its authored metadata can survive offline editing. A missing or unsupported authored object cannot be silently substituted.
- Mixed clip lengths need no common multiple for scene membership. A three-beat clip and a four-beat clip can coexist. A partial Score copy depends on the destination's ability to represent the prefix.
- Time expressed in beats, seconds, bars or frames uses the project's existing Score timing and the displayed transport position. Adjacent edges continue to meet when durations involve fractional beats.
- A clip stored only in Clips can refer to a project-library object. Library usage, replacement, deletion and undo must account for this reference even if no Score item uses it. Unplaced clips do not add events or execution dependencies to Score or Blue Live.

## Requirements

### Functional Requirements

- **FR-001** Provide a top-level Clips panel in every project, available alongside Score and Blue Live in the main or detached workbench. Opening, selecting or closing it produces zero project edits.
- **FR-002** Show one column for every root Score Track in Score order. Use the Track's own name as its heading. Give unnamed Tracks a numbered label such as **Track 1**. Group context can distinguish identical names. Offer Add Track Layer when none exist. Adding through Clips uses the same single history action and Track defaults as Score.
- **FR-003** Support create, rename, color, duplicate, reorder and delete for scenes. Duplicate immediately after the source. After save/reopen, undo and redo, preserve row order, identity and cell contents. Provide visible text names even when colors coincide.
- **FR-004** Give each bin a narrow leading control area and a SoundObject body. An occupied bin shows its clip name. A blank bin leaves the Track playing when its scene launches. An outlined square marks a scene Stop. Clicking empty space toggles the marker directly. Give the three states accessible names and keep the grid free of repeated “Keep Playing” text, per-bin dropdown arrows and add buttons.
- **FR-005** Rename and recolor a clip, choose Loop or One-shot, duplicate to another scene on the same Track, replace or clear it. Distinct copies own their mutable contents. Replacing a bin commits once with the expected prior occupancy. Row deletion identifies the row and allows cancellation.
- **FR-006** Copy one compatible Score Track item to a scene on its own Track. Copy one compatible Blue Live object to an explicitly chosen Track and scene. Preserve source content, ordinary clipboard and instrument/processor/mixer ownership. Offer a clear reason for an inadmissible source.
- **FR-007** Accept finite, positive-duration, Track-compatible SoundObjects and AudioClips, including eligible project-library Instances. Retain authored timing units, content, file offsets, channels, fades, internal repetition and references. Trackless Score layers, compound selections and incompatible containers have no automatic routing.
- **FR-008** Reflect Track and group lifecycle through the same Score operation. Deletion removes their cells in the same undo entry. An independently added Track receives neutral cells. Those operations must never reassign cells by row, column index or display name.
- **FR-009** Save scenes as optional project data. A project with no scenes keeps its existing file form when Launch Quantization and Launch Mode both have their defaults. Save either non-default setting even when the project has no scenes. Diagnose invalid, duplicate or dangling authored relationships before activating or replacing the open project.
- **FR-010** Preview and place either one clip or all Clip cells in one scene onto their matching Tracks at the captured Score playhead. Show the finite half-open span, affected Tracks, actual occupied intervals and count per Track. Stop and Keep Playing contribute zero placements.
- **FR-011** Honor each clip's own finite length and mode. One-shot ends naturally. Loop restarts the authored clip until the chosen span ends. A partial final placement must preserve the source prefix as an editable Score object or block confirmation with a remedy. Qualify at least ordinary file-backed audio with zero fades for partial tails. Keep whole copies available for all admitted sources.
- **FR-012** Reject any positive overlap with existing authored Score blocks on the affected Track. Revalidate all sources, destinations, timing, project identity and revision before committing everything as one action. No overwrite or ripple. Cancellation, stale requests and retries leave no partial or duplicate writes.
- **FR-013** Make every durable authoring or placement action a labeled, atomic undo/redo step, restoring identities, references, order and saved/dirty status. A Clips-only edit is inert during ordinary playback. A committed Score placement and its undo/redo follow normal Score playback reconciliation.
- **FR-014** Keep Blue Live’s Live Space, Live Code, Options, Sets, Manual Trigger and Repeat available in projects with or without Tracks. Copying is explicit. Authoring must work with unavailable engines or script runtimes and must never execute a script or play a clip just to inspect it.
- **FR-015** Provide keyboard access to the grid, cell state, scene controls, picker, preview and confirmation. Identify the selected scene/Track, mode, conflicts and disabled-action reasons. Restore focus to a valid cell or panel after cancellation, deletion or project change.
- **FR-016** Create SoundObjects in the destination bin. Double-click defaults to PianoRoll. The bin's context menu offers the registered, directly creatable Track-compatible SoundObject types. Double-click an occupied body to open its normal editor. Store the resulting authored item in the existing clip model. A single click, a double-click and a context-menu invocation are distinct gestures, each producing at most its own history action.
- **FR-017** The leading triangle starts a stopped Clips performance at beat zero. While it runs, new launches follow the project’s Launch Quantization. Its lit square stops that clip alone. A scene launch applies all occupied bins and explicit stops on the same musical boundary at audio control-block resolution. A blank bin preserves its Track's clip, phase and voices. All Tracks share the same clock, and at most one clip plays on a Track. One-shot ends at its authored extent and Loop repeats from the clip start until stopped or replaced. A clip can play any instrument that the Track can compile in the same realtime configuration. Use the normal Track or Arrangement generator, controls, tables, UDOs and mixer route. Csound owns opcode interpretation and optional p-fields.
- **FR-018** Show engine-confirmed playing state in every open Clips view. Start the Clips performance from a stopped Score on the selected realtime output. When the mixer and engine support metering, its routed source, bus and Master strips show the ordinary RMS and held peak readings. Transport Stop ends the performance and releases its voices. Project replacement, engine failure and clip removal clear the affected playback state. Launching is transient. A rejected scene start leaves the previous performance intact and explains what prevented the change. Score playback, offline rendering and Blue Live retain their established entry points.
- **FR-019** A playing Loop finishes its current pass and adopts the latest committed playable notes and duration at its next wrap. Multiple edits, Undo and Redo update the same instance. An empty pass stays active and silent. A rejected edit retains the accepted cycle. Removing or stopping the source cancels its pending cycle. A launched One-shot finishes its captured material.
- **FR-020** Clips and Score share the SoundObject clipboard. Expose Cut, Copy and Paste through bin menus and platform shortcuts. Paste one Track-compatible object into any bin at beat zero, preserving authored content, duration units, file references and intentional project-library links. Pasting onto a clip or Stop replaces it directly. One Undo restores the original bin. Preserve mode between bins and use One-shot for a timeline source. Copy is transient. Cut and Paste each form one independent history step.
- **FR-021** Save one launch quantization per project. Default to 1 Bar. Offer half, quarter, eighth and sixteenth notes and None. One Bar follows the Score meter map. During playback keep the outgoing clip sounding until the next grid line, then start the new clip at the position determined by its launch mode. Show queued and playing states separately. A later choice on the same Track supersedes its queued launch. The user can cancel a queued launch and leave the outgoing clip playing. Global Stop cancels the entire queue immediately.
- **FR-022** Save a project-wide **Launch Mode**, independent of Launch Quantization and each bin's Loop or One-shot setting. **Trigger from Start** is the default for new and existing projects. **Legato from Clip** uses the outgoing clip’s local position on the same Track at the switch, falling back to beat zero if that Track is silent. **Legato from Project** uses beats since the Clips transport started. Wrap either reference into the incoming clip’s length. Capture the mode when accepting a launch. A later setting change or Undo affects future requests. One-shots play the remaining portion once. File clips enter at their source offset and fade position. Note clips start with onsets at or after the entry beat.

### Existing Behavior & Data Compatibility

The Java Blue project, LiveData, LiveObjectSet and SoundObjectLibrary reader/writer at revision `3ca3f40579c4` are the legacy references. The Living Ocean is a real example of multiple LiveObjects in one Set and column. Opening it in Blue 3.0.0 preserves those relationships. The Track model and existing standalone SoundObject, disk, library and BlueShare formats continue to own their current content. [Track Layer foundation](../066-track-layer-foundation/spec.md) · [Blue Live parity](../065-blue-live-parity/spec.md) · [Legacy project fixture](../../examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue)

Scenes are a Blue 3.0.0 project extension. A legacy project starts with zero scenes and needs no conversion. Files saved with scenes or a non-default launch setting require a Clips-aware Blue for a lossless round trip. The project owns the rows, clips and references. Workbench layout owns docking, and the current window owns selection and preview. Copying never duplicates an audio file or redirects a Track. Clips-only edits enter project history. During a Clips performance, edits to a repeating source take effect at its own wrap. Materializing into Score is an ordinary Score edit.

### Key Entities

- **Scene** — a named, colored row with a stable identity, ordered within one project.
- **Track column** — a view of a real Score Track, identified together with its root group.
- **Slot** — the intersection of a scene and Track. It contains a clip, a Stop instruction or the neutral Keep Playing state.
- **Clip** — an independently owned finite Track item, with its own identity, name, color and Loop/One-shot choice. Its source file or deliberate library association can be shared.
- **Placement preview** — a disposable description of where and how much will be copied to Score, including any reason confirmation is unavailable.

## Success Criteria

- **SC-001** With zero Tracks and the engine stopped, opening both panels leaves the project clean. One explicit Add Track Layer action creates exactly one usable Track and one undo entry.
- **SC-002** A composer can create, reorder and reopen two scenes across two same-named Tracks in different groups with every cell, color, mode, reference and Track association preserved. Undo and redo each restore the expected saved/dirty state.
- **SC-003** A same-Track Score copy and an explicit Blue Live copy both survive source edits or deletion as independent authored objects. Deliberate library links and audio paths still refer to the intended resources. The legacy Set retains every original member.
- **SC-004** The four-bar example yields exactly six independently editable placements. One undo removes all six. Redo restores their identities and positions. A collision on the final Track or a stale preview produces zero placements.
- **SC-005** In a three-beat/four-beat scene, a supported partial prefix ends exactly at the chosen boundary. An unrepresentable cut identifies the affected clip before confirmation and allows an exact-cycle placement after the span is changed.
- **SC-006** Using the keyboard alone in either window, a composer can select a destination, edit a scene, copy a clip and accept or cancel a preview. Ordinary Score playback, render/export and Blue Live continue to work with unplaced clips and unavailable external resources.
- **SC-007** From a new scene, a composer can toggle Stop on and off, create a PianoRoll or choose another SoundObject type, and reopen the clip for editing. A double-click on a clear bin followed by one Undo returns to a clear bin. Starting from a Stop returns to that Stop. Opening and dismissing the context menu writes zero history entries. These outcomes apply in docked and detached Clips panels.
- **SC-008** Verify the Verse → Fill → Break example against the native clock and voice output. Test different clip lengths, one-shot completion, same-instrument overlap, atomic failure, direct Stop, project replacement and fresh playback. Confirm that starting, stopping and completing a clip leave the saved project and its undo stack intact.
- **SC-009** At the downbeat of project bar 3, switch from a four-bar loop that began on bar 2 into another four-bar phrase. Verify the audible first bar is 1 for Trigger from Start, 2 for Legato from Clip and 3 for Legato from Project. Verify independent Track positions in a scene, phase wrapping, a missing source, immediate switching and the saved mode.

## Assumptions and release scope

- New copies default to One-shot, preserving a single Score placement. Loop is a per-clip authoring choice, independent of internal file looping or SoundObject repeat. Scene rows impose no global clip length. Placement duration is chosen per operation.
- Blue 3.0.0 includes direct bin authoring, quantized launching on a Clips performance and Score transfer. Score and Clips each use the realtime transport in their own performance. Stop an active Score or audition before launching Clips. Per-clip grid overrides, simultaneous Score/launcher Track takeover and Return to Score, capture, recording, configurable creation defaults and automatic Set conversion are later work. [Runtime Score scheduling](../124-runtime-score-scheduling/spec.md)
