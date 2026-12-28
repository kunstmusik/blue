# Project Editing Specification

## Purpose

Edit supported project fields through one Rust document. See the [target lifecycle and verification](evidence.md). [Session evidence](../host-execution/evidence.md#edit-and-save-lifetime) describes the desktop save boundary.

## Requirements

### Requirement: Typed project changes

The document SHALL expose detached data and validated, reversible patches for the title and any supported timeline GenericScore text. It MUST preserve the first-score convenience operation. The desktop host MUST group a committed edit under a semantic label, keep drafts separate and preserve identity and savepoint state through undo and redo.

#### Scenario: Combined edit

- **WHEN** a user changes the title and score text together and applies them
- **THEN** one undo restores both fields and their earlier dirty state and redo restores the edit

#### Scenario: Uncommitted text

- **WHEN** a user discards a pending draft
- **THEN** canonical data and history remain unchanged

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. An edit by the user or an MCP client MUST NOT stop a healthy pass. Loss of trustworthy controls or observations MUST retire the affected pass without undoing the committed change. The running pass takes what a verified live reconciliation contract admits. Everything else waits for the next Play. Failed regeneration MUST disable fresh playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

#### Scenario: Commit, undo or redo a compatible live control

- **WHEN** a changed manual value or gate vector is compatible with the current performance
- **THEN** history advances as usual and the active run reconciles the new committed state. A pass that is still starting follows the new revision once it sounds

#### Scenario: Update or defer a committed automation edit

- **WHEN** an automation-only edit, undo or redo commits while a compatible compiled Score is sounding
- **THEN** an eligible definition update reconciles the current run. If live update is unsafe and the retained run remains valid, it keeps its established authority with a replay-required diagnostic. The committed edit and its exact inverse remain independently saveable

#### Scenario: Commit a control value the pass cannot take

- **WHEN** a control edit, undo or redo changes a value that is compiled into a healthy running pass
- **THEN** playback continues unchanged, the edit is saved in history and a notice says that it is heard on the next Play

#### Scenario: MCP edit the pass cannot take

- **WHEN** an MCP client commits an edit that a healthy running pass cannot take
- **THEN** playback continues unchanged, the edit is saved in history and the result says that it is heard on the next Play

#### Scenario: Edit the score or an instrument during playback

- **WHEN** any other edit, undo or redo commits during a healthy pass
- **THEN** playback continues, the edit is saved in history, a notice says that it is heard on the next Play if it changes the sound, and the controls of the pass stay live

### Requirement: Explicit safe saving

GPUI MUST open a positional project path read-only unless --edit-project is selected. Welcome and File → Open request editable projects. Edit mode SHALL apply pending edits before staging canonical XML, check for changed source bytes, refuse symlinks and read-only files and move the savepoint only after successful atomic replacement.

#### Scenario: Competing writer

- **WHEN** an external update is detected before replacement
- **THEN** save fails with the external content intact and local edits available for recovery

#### Scenario: Late close confirmation

- **WHEN** the draft or committed revision changes while closing a dirty window
- **THEN** a stale confirmation cannot discard the new work

### Requirement: Addressable score edits

The document SHALL expose stable document-local targets for supported GenericScore objects. A patch MUST require a matching document, target and revision and fail atomically on stale input.

#### Scenario: Second of two similar objects

- **WHEN** a user commits an edit to the second of two equally named scores
- **THEN** only the selected score changes, undo and redo preserve both identities and save and reopen preserve the result

#### Scenario: Replaced document

- **WHEN** a draft refers to an object in a previously opened project
- **THEN** applying it fails without changing history or playback

### Requirement: Target-bound drafts

Switching the active text editor away from a pending draft SHALL require an explicit decision. Transient selection and draft state MUST stay outside XML and history. A layer’s authored automationSelectedIndex is persistent project metadata and SHALL participate in undo and redo. A committed score edit MAY retain the selected keys before and after the edit as desktop undo metadata.

#### Scenario: Cancelled switch

- **WHEN** a user cancels switching away from a modified score
- **THEN** the original target, text and focus remain and no history entry is added

#### Scenario: Distinguish current point from authored line selection

- **WHEN** a user hovers or selects a point, then explicitly changes the layer's saved line
- **THEN** the transient point state creates no history entry and only the authored line change persists and can be undone

### Requirement: Scalable score geometry

New score controls SHALL use rem-relative sizing or a shared conversion for pixel-only APIs. Pointer targets and paints MUST use the same resolved geometry.

#### Scenario: Changed rem baseline

- **WHEN** a score row is laid out with a larger rem baseline
- **THEN** the row scales and clicking its visible center selects the same object without changing timeline or editor zoom

### Requirement: Score timeline navigation

The document SHALL expose the same detached score timeline to native Rust and WASM. An editable GPUI project SHALL present its actual layers and sound objects using local beat positions. Selecting a GenericScore MUST address its existing edit target and honor the current draft. Opening a nested PolyObject, returning and changing timeline magnification MUST leave project content, app zoom and history unchanged.

#### Scenario: Repeated names at different levels

- **WHEN** a composer opens a nested PolyObject and selects a GenericScore with the same name as a parent score
- **THEN** the view uses the child’s local beat positions and opens the child’s text through the existing draft switch

#### Scenario: Cancel selection

- **WHEN** the current draft is modified and the user cancels a selection from the timeline
- **THEN** the previous target, edits and undo history survive

#### Scenario: Independent magnification

- **WHEN** the composer changes timeline magnification or application zoom
- **THEN** visible objects and hitboxes stay aligned and the saved musical coordinates do not change

#### Scenario: Source and layer coverage

- **WHEN** a project has muted or empty layers, pattern rows or tracks with audio
- **THEN** the projection preserves group and layer order, identifies pattern sources separately from scheduled events and reports the track audio count

#### Scenario: Unsupported playback

- **WHEN** a project loads but cannot generate CSD
- **THEN** its score remains available for inspection and supported edits without starting an engine

### Requirement: Generic instrument body editing

Native Rust and WASM MUST provide document-local arrangement targets and reversible body edits for GenericInstruments. The GPUI Orchestra tab SHALL edit the selected body with the same draft protection, history, save and playback rules as score text. Body editing MUST preserve the instrument class. Explicit replacement is limited to the classes supported by the reversible instrument replacement operation.

#### Scenario: Edit a second instrument

- **WHEN** a composer selects the second of two identically named GenericInstruments and commits its body with score edits
- **THEN** only the intended fields change, one undo restores both, redo restores both edits and the canonical save reopens with the new body

#### Scenario: Invalid combined patch

- **WHEN** a combined edit has an invalid XML character, wrong target, unsupported class, foreign document or stale revision
- **THEN** no field, history entry, revision or runtime state changes

#### Scenario: Pending instrument switch

- **WHEN** a user cancels changing assignments while an instrument edit is pending
- **THEN** the existing selection, score, instrument draft and savepoint remain intact

#### Scenario: Changed playback source

- **WHEN** the instrument body is applied during playback or generation
- **THEN** the running pass continues, takes the body where the live contract admits it, and only the committed document may supply the next CSD

### Requirement: Docked GenericScore editing

When an editable project has a GenericScore, the workbench SHALL display a dockable Score Object Editor with the selected object's name and Csound text. It MUST keep score columns intact with horizontal scrolling and share one target-bound draft with project history. Read-only projects MUST NOT gain a writable score editor. Projects without a GenericScore MUST NOT gain writable GenericScore text. Other supported placed object families can use the same dock for their own editors.

#### Scenario: Pick from timeline or list

- **WHEN** a composer accepts a GenericScore selection with the editor hidden or behind Output
- **THEN** the workbench reveals the editor in its current dock, focuses the matching text and leaves other project data unchanged

#### Scenario: Cancel while the editor is hidden

- **WHEN** a composer cancels a switch from a pending draft with the editor hidden
- **THEN** the current target and draft survive and the dock remains hidden

#### Scenario: Continue editing

- **WHEN** a composer applies or saves a score edit, changes app zoom or resets layout
- **THEN** the score panel retains its text and selection for the same target while Apply and Save follow the existing history and savepoint rules

### Requirement: Reversible render range and loop edits

Native Rust and WebAssembly SHALL expose revision-bound render range and loop edits with inverses. GPUI SHALL use the current document history for these edits and keep them available independently of runtime availability.

#### Scenario: Select an audition passage

- **WHEN** the user drags in either direction on the editable root score time bar
- **THEN** the completed gesture sets an ordered range in one history entry, using enabled snap unless Shift bypasses it
- **AND** a click sets the start and clears the end, while a cancelled gesture leaves the document untouched

#### Scenario: Protect other content

- **WHEN** a stale patch or invalid range is submitted, or the desktop has an unresolved draft
- **THEN** no transport edit changes the document, draft, generated result or running performance

#### Scenario: Save and revisit

- **WHEN** a user changes the range or loop, saves, undoes and redoes
- **THEN** the saved XML restores the selected values and history restores identity, dirty state and the corresponding generated result
- **AND** an active pass keeps playing the range it was compiled with, its playhead stays with what sounds, and the next Play uses the new range

### Requirement: Stable project target identity

The document SHALL keep a placed object's identity across sibling reorder and undo. New copies MUST receive fresh identities. Saving SHALL exclude editing identities.

#### Scenario: Repeated names

- **WHEN** two same-name objects trade positions and the second target receives a text change
- **THEN** only the originally addressed object changes and the timeline agrees with the target list

#### Scenario: Detached subtree

- **WHEN** a subtree is copied, removed and restored
- **THEN** the copy has independent descendant identities and undo restores the detached keys without recycling them on a new branch

### Requirement: Atomic changes and trusted history travel

One desktop command SHALL form one reversible transaction. The document MUST reject stale or invalid edits atomically, including stale equal-value edits. History SHALL distinguish a revisited savepoint from an abandoned branch.

#### Scenario: No-op with redo

- **WHEN** a valid desktop edit leaves values unchanged after undo
- **THEN** the revision, redo entry and playback remain unchanged

#### Scenario: Revisit a savepoint

- **WHEN** a saved text edit is followed by a transport change and an undo
- **THEN** the saved state is clean again at a newer revision and a patch based on the old revision is rejected

### Requirement: Project markers and snap controls

The score SHALL support adding, moving, renaming and removing project markers and setting snap enablement, snap value and marker visibility. A committed change MUST survive XML reload and reverse as one desktop history entry.

#### Scenario: Drag one marker

- **WHEN** a composer releases a marker after multiple pointer moves
- **THEN** only that marker moves and undo restores its original authored time

#### Scenario: Cancel a drag

- **WHEN** a gesture loses its editing context or is cancelled
- **THEN** the canonical project and the history remain unchanged

#### Scenario: Choose a grid

- **WHEN** the composer enables snapping and selects a grid value
- **THEN** the ruler uses that grid and the project retains both settings

### Requirement: Moving and resizing a score placement

A composer SHALL be able to move one placed GenericScore within a sound layer and resize it from either edge. Undo MUST restore the original time values, selection identity and generated content.

#### Scenario: Equal names

- **WHEN** a composer moves one of two identically named phrases and undoes the move
- **THEN** the other placement is unchanged throughout and the first returns to its original position

#### Scenario: Resize

- **WHEN** a valid edge drag ends
- **THEN** one history entry changes the span and leaves the opposite edge fixed within the authored time resolution

#### Scenario: Interrupted edit

- **WHEN** the gesture is cancelled or its document changes
- **THEN** the preview disappears without committing a stale placement

### Requirement: Creating, duplicating and deleting score phrases

A composer SHALL be able to create, duplicate and delete individual GenericScore placements on supported sound layers. Each operation MUST preserve unrelated contents and remain independently reversible.

#### Scenario: Empty layer

- **WHEN** a composer adds the first GenericScore
- **THEN** the new phrase is selectable and editable and can be removed by undo

#### Scenario: Independent duplicate

- **WHEN** a composer changes the copied phrase
- **THEN** the original phrase keeps its text, position and key

#### Scenario: Delete and undo

- **WHEN** a selected phrase is deleted and restored
- **THEN** its exact identity and position return and no draft writes into another phrase

#### Scenario: Create on a snapped grid

- **WHEN** the composer adds a phrase between grid lines with snap enabled
- **THEN** its local start is the preceding grid position and its color matches the layer

#### Scenario: Interrupted menu

- **WHEN** the document, draft or navigation changes before a menu choice
- **THEN** the old choice cannot modify the project

#### Scenario: XML size and depth

- **WHEN** a new placement would exceed the supported XML nesting depth
- **THEN** the unsupported insertion is rejected before the layer or its keys change
- **AND** if later edits exceed the XML reader's aggregate limits, desktop and WASM publication fail without replacing the file or advancing a savepoint

### Requirement: Public edit and private history boundaries

Native document editing MUST expose distinguishable error cases for invalid input, stale targets or revisions, wrong documents and exhausted capacity. Public edits SHALL contain only authorable commands. The document MUST keep restoration payloads private and retain strict named-field validation and existing WASM diagnostic text.

#### Scenario: Invalid or stale public command

- **WHEN** a caller submits a stale command or tries to deserialize an internal restore
- **THEN** the command fails without changing history, revision or document state

#### Scenario: Undo of a destructive edit

- **WHEN** the owning linear history undoes and redoes removal
- **THEN** the restored placement has its original key and ordering, and replay through a different document or branch is rejected

### Requirement: Reversible score layer properties

Native and WASM documents SHALL accept named, revision-bound edits to layer name, color, mute, solo and supported height without changing unrelated content, order or identities. The desktop SHALL publish a changed edit through one history entry and keep a running pass playing. A linked Audio gate eligible for live reconciliation follows the Mixer gate contract.

#### Scenario: Mute and restore a mixed layer

- **WHEN** the composer changes event flags, saves, undoes and redoes
- **THEN** generated events follow mute and solo scope, clips retain their positions and saved state follows history

#### Scenario: Audio authority

- **WHEN** the mixer is active and a track uses Audio mode
- **THEN** the header changes its linked channel without touching stored event flags and refuses an unlinked change

#### Scenario: Stale or unsupported property

- **WHEN** the target revision is stale, a name is invalid or the requested height is unsupported
- **THEN** the document, pending work and redo state remain unchanged

### Requirement: Atomic edits to groups of score phrases

Native and WASM documents SHALL support validated batch movement, removal and detached copy and paste of GenericScore phrases. Moves SHALL preserve keys and relative timing to the precision of each authored unit, paste SHALL allocate fresh keys, and undo SHALL restore sibling and audio clip order and stable identities.

#### Scenario: Transfer and restore

- **WHEN** a composer moves selected phrases to different layers by one shared time and layer offset
- **THEN** one history step moves the group and undo restores the original placements, ordering and selection

#### Scenario: Paste after cut

- **WHEN** a composer cuts several phrases and pastes at an eligible beat and row
- **THEN** new phrases retain the relative spacing of the detached material without sharing runtime identities

#### Scenario: Invalid member

- **WHEN** a member, revision, timing or destination is invalid
- **THEN** the entire edit fails without partial publication or loss of redo

### Requirement: Placed sound object properties

Native and WASM documents SHALL expose revision-bound editable name, color, start, duration, time behavior and repeat point for supported placed GenericScore and PolyObject items, preserving authored time units, unrelated fields, nested references and keys.

#### Scenario: Change a group and its nested score

- **WHEN** a composer edits a group property and changes a child
- **THEN** undo and redo restore the corresponding XML, generated content and identities and saved projects reopen with their authored timing

#### Scenario: Reject a bad property

- **WHEN** an edit has an invalid coordinate, unsupported target, wrong document or stale revision
- **THEN** the document and retained history remain intact

### Requirement: Reversible PatternObject steps and row mute

Native and WASM documents SHALL expose revision-bound pattern steps, row mute and common object properties for directly placed PatternObjects on supported layers and tracks, including inside PolyObjects. A paint stroke SHALL be atomic and reversible.

#### Scenario: Paint and reload an existing pattern

- **WHEN** a composer enables steps or mutes a row in a placed pattern
- **THEN** only the requested values change, XML reopens with the same rhythm and generated realtime and disk CSD agree with the reference
- **AND** undo and redo restore each state with the same placement identity

#### Scenario: Invalid or ineffective edits

- **WHEN** a batch includes an invalid cell, stale revision, foreign or unsupported target, or only unchanged values
- **THEN** the document and existing undo and redo state remain unchanged

### Requirement: Reversible pattern row text

The document SHALL edit one name or one score in a directly placed pattern through a typed, revision-bound operation and preserve all other row and placement data on native and WASM.

#### Scenario: Rename and rescore

- **WHEN** a pattern row is renamed and then given multiline Csound text
- **THEN** the new name and exact text survive XML reload, only the score changes generated events, and undo and redo restore the prior and new states

#### Scenario: Rejection and no change

- **WHEN** an edit is unchanged, malformed, stale, contains invalid XML text or points at an absent row
- **THEN** the document revision and history remain intact

### Requirement: Reversible pattern arrangement

A placed pattern SHALL allow atomic row addition, removal, reordering and changes of beat or subdivision count through the existing native and WASM document APIs. The final index of a move SHALL identify the requested destination.

#### Scenario: Rearrange whole patterns

- **WHEN** a user adds a row, reorders it, removes a row and undoes the changes
- **THEN** each row keeps its name, score, flags and steps and the original order and CSD return

#### Scenario: Resize a rhythm

- **WHEN** a user edits an axis to a count in 1–64
- **THEN** beat changes preserve the matching prefix and pad new steps with silence, subdivision changes clear the steps, and undo restores the displaced data
- **AND** a rejected, stale or unchanged operation leaves the document, revision and history intact

### Requirement: Reversible note movement in placed piano rolls

The project document SHALL expose the ordered notes and grid of a directly placed PianoRoll and accept a validated operation moving one note in local time and pitch without reordering notes or changing unrelated data.

#### Scenario: Move a note in a nonstandard tuning

- **WHEN** a current operation changes one note on a thirteen-degree scale
- **THEN** the note's start and pitch, saved XML and realtime and disk CSD agree with the TypeScript model, including after reload
- **AND** undo and redo restore the corresponding coordinates, identity and content

#### Scenario: Reject a stale or out-of-bounds note operation

- **WHEN** the request has an obsolete revision, unknown placement or note, invalid time or invalid new pitch
- **THEN** the document and history are unchanged and an available redo remains available

### Requirement: Reversible note resizing in placed piano rolls

The project document SHALL accept a single atomic change to the local start and duration of one ordered note in a directly placed piano roll on native and WASM hosts. The edit SHALL preserve note order, pitch, custom fields, template overrides, tuning, placement identity and all other authored data.

#### Scenario: Shorten the same note from both ends

- **WHEN** a composer changes the first 8.00 note of the beat-five placement in `examples/soundObjects/pianoRoll.blue` from local (start, duration) of (0, 4) to (0, 3) and then (1, 2)
- **THEN** each change advances the revision once, provides a reversible change to the native caller and reports a change to WASM consumers
- **AND** saved XML and both realtime and disk CSD agree with live TypeScript at each step and after canonical reload, including the generated (start, duration) pairs (5, 3), (5, 2.25) and (5.75, 1.5)

#### Scenario: Restore exact timing across a save

- **WHEN** a desktop user saves after the first resize, performs the second, undoes both edits and redoes both
- **THEN** each resize has one “Resize Piano Roll Note” history entry and each step restores the corresponding timing, order, placement identity and generated content
- **AND** the desktop project is clean exactly at the saved state
- **AND** an edit made after undo starts a new branch without reusing an obsolete revision

#### Scenario: Compile while editing in JavaScript

- **WHEN** a JavaScript consumer submits a resize during compilation
- **THEN** the wrapper cancels that compilation only when the document accepts a changed pair, returns false for a no-op and reports invalid requests as errors

#### Scenario: Keep local timing independent of the view and playback

- **WHEN** a valid edit retains a signed start, uses a positive duration shorter than the visual drag minimum or extends beyond the previous roll extent
- **THEN** the document stores the supplied times without clamping to the view or placement, and can save and reload them without an available playback engine

#### Scenario: Reject invalid timing and stale targets atomically

- **WHEN** an edit has a malformed payload, wrong document, stale revision, missing or incompatible placement, unknown index, nonfinite timing or a changed pair with nonpositive duration, nonfinite end or an end that fails to advance past the start
- **THEN** it reports an error without changing project content or revision, or disturbing the caller's undo history, saved state or pending playback
- **AND** any available redo remains usable

#### Scenario: Preserve a historical zero duration

- **WHEN** a current edit supplies the exact stored timing of a note, even one loaded with zero duration
- **THEN** it reports no change and preserves revision and the caller's history, redo and pending playback
- **AND** a subsequent valid resize can be undone to that exact original timing without making zero a valid new duration

### Requirement: Reversible piano roll note creation and removal

The document SHALL append one validated note or remove one revision-bound note in a directly placed roll on native and WASM hosts. Runtime note identities SHALL be unique within a document, survive sibling edits and replay, and stay outside authored XML.

#### Scenario: Append with inherited settings

- **WHEN** a current edit adds a note at a nonnegative local time with valid pitch and finite positive duration that advances the end
- **THEN** the note follows all existing notes, uses the roll's field defaults and inherits the template
- **AND** the revision advances once and canonical XML and both CSD profiles agree with live TypeScript, including on reload without an engine

#### Scenario: Restore a removed note

- **WHEN** a user removes a middle or last note, saves and undoes the removal
- **THEN** its exact key, order, timing, fields and override return and surviving notes retain their keys even when two notes look identical
- **AND** redo removes the same event and a branch after undo never recycles an abandoned key

#### Scenario: Reject invalid structural edits

- **WHEN** the payload is malformed, the target is stale or incompatible, a note is missing or the new start, pitch or duration is invalid
- **THEN** the entire edit fails without affecting identity, content, revision, redo, the saved state or pending compilation

### Requirement: Atomic changes to a group of piano notes

The document SHALL accept typed moves, resizes and removals of multiple distinct existing notes on a directly placed roll. A changed batch SHALL advance one revision, produce one native inverse and retain unrelated data, note keys and authored order.

#### Scenario: Edit a chord and undo

- **WHEN** notes 0 and 2 of the first placement in pianoRoll.blue move one beat and one scale degree, then lose one beat from the left, then are removed
- **THEN** each command produces the same XML, ordered notes and realtime and disk CSD as live TypeScript, including after reload
- **AND** undo and redo restore each exact state including fields, templates and stable identities independently of engine availability

#### Scenario: Reject an invalid set before editing

- **WHEN** a group is empty, repeats an index, includes a missing note, contains an invalid late value, uses stale targets or mixes payload shapes
- **THEN** the request fails without changing any note, revision, history or pending compilation
- **AND** a fully unchanged valid move or resize reports no change and retains redo

### Requirement: Paste a complete piano roll phrase atomically

The document SHALL copy selected notes in selection order into a detached native value and accept one typed paste operation on a placed roll, preserving intervals, durations, representable fields and template overrides. Each paste SHALL append its notes with distinct new identities and undo or redo in one step.

#### Scenario: Reuse a phrase

- **WHEN** a selected phrase with differing starts, field values and a template override is pasted on a valid beat and pitch
- **THEN** the earliest start and first selected pitch anchor the result, and previously existing notes keep their keys and order
- **AND** canonical reload preserves the pasted data and matches live TypeScript XML and realtime and disk CSD for supported cases on native Rust and both WASM targets
- **AND** undo removes just those notes and redo restores the same identities and complete payloads without depending on the clipboard or an engine

#### Scenario: Refuse an unsafe phrase

- **WHEN** a request is stale, empty, malformed or contains a late invalid pitch, time, field, or template
- **THEN** the operation fails without consuming identities, changing the document, invalidating compilation or dropping redo

### Requirement: Update core piano roll properties

A placed roll SHALL expose its authored instrument, template, scale name, base frequency, pitch generation method and transposition. A named patch SHALL change all editable values atomically at the captured document, revision and target, preserving ratios, note data and runtime identities.

#### Scenario: Change pitch output and replay

- **WHEN** the user changes the instrument, template, base frequency, pitch generation or transposition
- **THEN** a changed operation advances one revision and supports exact undo and redo
- **AND** the projection, XML and both CSD profiles agree with live TypeScript on the covered examples, including after reload, across native Rust and WASM

#### Scenario: Preserve explicit note overrides

- **WHEN** changing the roll template would make an explicit note override indistinguishable from inheritance after XML reload
- **THEN** the editor diagnoses the collision and leaves the roll and history unchanged

#### Scenario: Reject invalid properties and preserve redo

- **WHEN** validation fails, a request is stale or the values are unchanged
- **THEN** no partial edit, revision change, redo loss or compilation cancellation occurs
- **AND** valid edits do not require running an engine

### Requirement: Replace a placed piano roll tuning

The document SHALL accept Scala text and reset to 12TET through typed reversible operations. The complete tuning SHALL survive XML reload and determine generated pitches without rewriting note coordinates.

#### Scenario: Load a different period

- **WHEN** the composer imports a smaller scale with a non-octave period
- **THEN** degree zero is unison and the last declared interval is the period
- **AND** the original note keys, pitches as authored, overrides, fields and other rolls remain intact through undo and redo

#### Scenario: Reject malformed input or ignore unchanged tuning

- **WHEN** an import is invalid, too large, stale or equivalent to the current scale
- **THEN** it does not advance history, interrupt playback or discard redo

### Requirement: Edit piano roll field definitions

The document SHALL expose ordered field definitions and apply typed changes atomically while retaining note keys, templates and unrelated values.

#### Scenario: Change a field with existing notes

- **WHEN** the composer adds, updates, moves or removes a definition
- **THEN** each note keeps the values associated with its surviving fields and new fields use their defaults
- **AND** undo restores the original definition order, note value order and removed values

#### Scenario: Protect authored values and references

- **WHEN** a change would cause a duplicate, break a template reference or silently change an existing value
- **THEN** it fails without affecting history, playback or the project

### Requirement: Edit values and template of placed piano notes

The document SHALL apply a batch of values to one definition atomically and replace or clear one note's optional template without changing note identity or unrelated values.

#### Scenario: Change the sound of a chord

- **WHEN** one or more valid note values change or a note gets a different template
- **THEN** XML reload and score generation use the edited values and templates
- **AND** undo and redo restore the exact original and edited state including keys and authored field order

#### Scenario: Reject invalid or obsolete data

- **WHEN** values are out of range, fractional for a discrete field, duplicated, detached or stale
- **THEN** no partial change or playback invalidation occurs

### Requirement: Change a placed roll's snap and ruler

The document SHALL edit only the targeted roll's snap and ruler settings through validated reversible operations and expose the effective grid and display formats.

#### Scenario: Configure local timing

- **WHEN** a valid step, toggle or local display change is committed
- **THEN** only that roll changes, and its XML reload, undo and redo retain the authored settings
- **AND** global ruler inheritance leaves local settings intact

#### Scenario: Keep invalid timing out of the project

- **WHEN** the format or step is unknown, stale or unchanged
- **THEN** history, the current grid and playback are unaffected

### Requirement: Retain authored piano roll text during edits

The document SHALL preserve significant text and allow updating unrelated properties of an existing field without reinterpreting its name as a new name.

#### Scenario: Change a legacy field's default

- **WHEN** a valid update changes a numeric property but leaves the loaded name intact
- **THEN** the same field name, note values and associations survive save, reload, undo and redo
- **AND** newly entered names still have to satisfy the current naming rules

### Requirement: Reversible arrangement editing

Native and WASM callers SHALL be able to create GenericInstruments, edit names, IDs, enabled state, body, comments and global text, remove assignments and copy and paste independent GenericInstruments. The document MUST validate the originating document, revision, stable target, clipboard and affected references before publication. Only an opaque history record may restore a detached runtime key.

#### Scenario: Change identifiers and restore membership

- **WHEN** an assignment is renumbered, removed and restored through history
- **THEN** its stable identity follows the assignment, its order and supported routing are recovered and a newly created assignment has a distinct identity

#### Scenario: Invalid or unsafe assignment edit

- **WHEN** an edit has a stale target, invalid ID, ambiguous dependency, malformed paste or invalid text
- **THEN** the document, history state and generation remain unchanged and the caller receives a diagnostic

#### Scenario: Authored fields and independent copies

- **WHEN** a GenericInstrument is edited with other pending text, copied and pasted, then saved and reopened
- **THEN** the original and copy retain independent authored fields and embedded opcodes and supported generated projects match the live TypeScript reference

### Requirement: BlueSynthBuilder performance editing

The document SHALL expose typed interface data and support reversible instrument control edits and preset recall. A change MUST preserve the owning assignment, unrelated values and automation identities.

#### Scenario: Change a bound control

- **WHEN** a valid value is submitted for a nested control
- **THEN** the widget and its fixed binding agree after save and reload, the next generation uses the change and undo restores the original state

#### Scenario: Recall an authored preset

- **WHEN** a compatible preset is selected
- **THEN** accepted settings and the selected preset change together, and undo and redo restore their exact states

#### Scenario: Reject a conflicting write

- **WHEN** the target is stale, a binding is ambiguous, a member is invalid or a value is under automation
- **THEN** the edit fails before any part is published, preserving the prior revision and redo history

### Requirement: BlueSynthBuilder instrument drafts

A builder instrument SHALL accept reversible edits to its code, always-on text, globals and comments without replacing controls or UDO definitions.

#### Scenario: Edit a builder

- **WHEN** an instrument draft is applied and saved
- **THEN** undo and redo preserve the assignment, interface and unrelated project data and reload retains the applied code

### Requirement: BlueSynthBuilder interface authoring

The document SHALL accept typed reversible interface edits while preserving unrelated data and control identities.

#### Scenario: Author a control

- **WHEN** the user adds a widget to an existing group and changes its position, size or properties
- **THEN** history restores the exact affected controls and the saved interface reopens with authored dimensions

#### Scenario: Protect linked controls

- **WHEN** a requested design edit has invalid geometry, a stale or repeated target or an unsafe binding
- **THEN** the operation fails atomically and leaves the previous history intact

#### Scenario: Configure the grid

- **WHEN** the user changes grid style, spacing or snapping
- **THEN** the settings survive save and participate in undo and redo

### Requirement: BlueSynthBuilder groups and detached copies

The document SHALL apply grouping and paste operations atomically and preserve existing bindings.

#### Scenario: Move into a group

- **WHEN** related siblings are grouped or ungrouped
- **THEN** existing child identities are retained and undo restores the previous order and positions

#### Scenario: Reuse controls

- **WHEN** a detached copy of a nested control is pasted
- **THEN** the pasted tree has distinct identities and safe replacement keys and survives reopen

### Requirement: BlueSynthBuilder preset authoring

The document SHALL validate reversible preset management commands against the current assignment and its named controls.

#### Scenario: Capture and recall settings

- **WHEN** the user captures a control state, changes it and recalls the preset
- **THEN** the saved preset values and selected ID survive history replay and reopen

#### Scenario: Organize preset folders

- **WHEN** the user moves, copies or deletes an entry
- **THEN** existing identities and unaffected selections survive, copies use fresh IDs, and invalid destinations produce no partial edits

### Requirement: Stable mixer inserts

The document SHALL address mixer entries by document-local identity and publish validated changes through revision-bound history.

#### Scenario: Reorder effects that share a name

- **WHEN** one insert moves between pre and post chains
- **THEN** its identity and bindings follow it and undo restores its original position without changing its neighbor

#### Scenario: Reject unsafe changes

- **WHEN** a command targets an obsolete entry or revision, an invalid destination or deletion of a referenced parameter
- **THEN** the document, history and live targets remain unchanged

### Requirement: Project effect editing

The document SHALL apply an edit to one identified project effect as one reversible change, protecting sibling effects, bindings and previously authored opcode content.

#### Scenario: Change a project effect

- **WHEN** a knob value or a complete validated definition is submitted at the current revision
- **THEN** only that effect changes, generated CSD uses the new values and undo and redo restore the exact previous and next states

#### Scenario: Reject invalid or stale effect changes

- **WHEN** a send, deleted entry, stale revision, invalid field or unsafe widget operation is submitted
- **THEN** the document and history remain unchanged

### Requirement: Stable mixer channel targets

Each source, Subchannel and Master SHALL have a stable key scoped to one open document. Mixer operations SHALL validate document, revision, target kind and identity before changing project data.

#### Scenario: Two similar strips

- **WHEN** an edit addresses one of two identically captioned strips and history replays it
- **THEN** the key selects the same strip and its entries throughout, and no runtime key is written to XML

#### Scenario: Obsolete target

- **WHEN** a command refers to another document, a removed strip, a reused label or a stale revision
- **THEN** it fails without advancing revision, changing an entry, disturbing redo or stopping playback

### Requirement: Mixer gates and linked score state

Mute and solo SHALL preserve independent event flags. A linked Audio track and the corresponding mixer strip SHALL edit the same mixer state. Master supports mute only.

#### Scenario: Linked and unlinked tracks

- **WHEN** a channel is muted from Mixer and then unmuted from its linked Audio header
- **THEN** both views agree after each edit, undo, redo and reload, while an unlinked Audio header remains inactive and Event flags survive

#### Scenario: Solo a Subchannel

- **WHEN** an enabled send feeds a soloed, unmuted Subchannel while the source also goes dry to Master
- **THEN** the send remains audible and the excluded direct output stays closed. Explicit mute takes precedence without clearing solo

#### Scenario: Master and bypass

- **WHEN** a command includes Master solo or the user operates a gate with Mixer bypassed
- **THEN** the unsupported gate edit makes no partial change. Master mute on an enabled mixer silences the output

### Requirement: Linked mixer groups and tail time

A group rename SHALL change the associated score group and mixer list atomically. Extra render time SHALL accept finite nonnegative score beats and preserve fractional values.

#### Scenario: Disjoint old names

- **WHEN** a uniquely linked group is renamed and then undone
- **THEN** both old names return exactly, even when they differed, and another group with the same caption remains unchanged. Blank names and the trimmed literal `null` cannot become new names

#### Scenario: Duration and rejection

- **WHEN** a tail of 0.75 beats at 120 BPM is accepted, followed by a negative or nonfinite value
- **THEN** the valid duration survives save and reload and extends the enabled render by 0.375 seconds. The invalid request creates no history

### Requirement: Reversible mixer levels

Native and WASM edits SHALL accept finite manual strip levels from −96 to +12 dB inclusive and preserve unrelated parameters, stored automation and mute state.

#### Scenario: Precise change

- **WHEN** a user sets a single manual channel to −12 dB and saves, undoes and redoes
- **THEN** only its gain changes, its parameter ID survives and the reloaded render reproduces the saved gain. A −96 dB setting remains distinct from mute

#### Scenario: Ineligible change

- **WHEN** a request is out of range, malformed, stale or targets an automated level
- **THEN** the command is rejected without changing any value, automation, history position or prepared playback

### Requirement: Project panning controls

The document SHALL preserve and edit panning enablement, the project pan law and boost, and each strip’s mode, position, width and two independent side positions through reversible typed operations.

#### Scenario: Mode changes preserve stored controls

- **WHEN** a user edits width, switches to Dual Pan, crosses the two sides, disables panning and later restores Stereo Pan
- **THEN** the shared position and original width return, untouched fields and automation survive, and undo and redo preserve all parameter IDs

#### Scenario: Reject incompatible input

- **WHEN** a request supplies an unknown mode or law, a nonfinite or out-of-range fraction, or a manual value for an automated field
- **THEN** the entire edit fails without changing the project or its history

### Requirement: Project effect creation and independent copies

New, duplicated and pasted effects SHALL be validated as complete instances in the destination chain. Each copy SHALL have independent mutable state and fresh entry, widget and parameter identities as appropriate to their scopes.

#### Scenario: Duplicate an authored effect

- **WHEN** an effect with nested controls, private opcodes, parameter data, code and comments is duplicated
- **THEN** the copy is adjacent and edits to it leave the source and previous siblings intact. Undo removes only that copy and redo restores its exact identities

#### Scenario: Retained automation and destination depth

- **WHEN** a copied effect contains enabled automation or retained points and is pasted into a deeper group
- **THEN** a valid paste remains undoable after save and redo restores the same keys and curve. If the destination would exceed the XML depth limit the paste is rejected before publication

#### Scenario: Reject unsafe transfer

- **WHEN** a payload is malformed, a destination is stale, or a cut would orphan referenced parameters
- **THEN** nothing is inserted or removed. A failed cut preserves the previous clipboard and redo branch

### Requirement: Safe mixer output graphs

Native and WASM routing edits SHALL validate the proposed graph before publication. Eligible destinations are unambiguous Subchannels and Master. Every output and send edge participates, including bypassed and zero-amount sends.

#### Scenario: Valid reverse display order

- **WHEN** one Subchannel feeds another Subchannel displayed earlier
- **THEN** the route is accepted and the next render processes dependencies in order, preserving displayed strip order

#### Scenario: Reject feedback or ambiguity

- **WHEN** a proposed change closes an output, send or mixed cycle, targets a source, routes from Master or creates a name or compiled alias collision
- **THEN** the whole proposal fails with an actionable reason. The old graph, revision, playback and redo state survive

#### Scenario: Repair existing damage

- **WHEN** an existing project contains an unresolved destination and a user corrects it without adding a routing error
- **THEN** the repair succeeds without rewriting unrelated legacy paths

### Requirement: Subchannel lifecycle

Adding, renaming or removing a Subchannel SHALL be a single reversible change that accounts for incoming routes, owned chains, associated references and stable identity.

#### Scenario: Rename and remove a Subchannel

- **WHEN** a Subchannel has incoming outputs and multiple pre and post sends and is renamed and then removed
- **THEN** rename retargets each path. Removal routes each path separately to Master. Undo restores the exact old destinations, strip position, parameters, entries and keys

#### Scenario: Hidden references

- **WHEN** an operation would silently rebind an unresolved name, break a legacy alias-routed output or delete an owned automation curve
- **THEN** it is rejected without changing the project. A detached effect cannot later bind to a replacement Subchannel by name alone

#### Scenario: Unsafe external reference

- **WHEN** a Subchannel is still required by a linked track, a known named Csound writer, a stored channel selection or an assigned parameter that the edit would orphan
- **THEN** the unsafe operation is declined with a reason and no code, assignment or widget is silently rewritten

### Requirement: Independent project sends

The document SHALL support creation, retargeting, manual level editing, cross-strip moves, duplication and copying of sends with the same routing checks as outputs. A send amount SHALL be finite and linear from zero to one.

#### Scenario: Insert and move

- **WHEN** the user adds a send to an eligible chain and moves it to another eligible strip and tap
- **THEN** the new send starts enabled at unity. The move retains the entry, amount parameter, mode, curve and destination. Undo restores the original owner, slot and gates

#### Scenario: Copy and rename

- **WHEN** a copied send’s destination is renamed before paste
- **THEN** paste follows that Subchannel’s identity. The copy gets fresh entry and parameter IDs, the authored amount as its manual value and the original curve with automation disabled. It remains undoable even with curve points

#### Scenario: Refuse an unsafe copy or edit

- **WHEN** a copied Send’s destination Subchannel was deleted and replaced under the same name, a paste would close a cycle, or a manual write would compete with automation
- **THEN** the project, clipboard, selection and undo history remain unchanged

### Requirement: Project meter preferences

The project SHALL preserve and reversibly edit meter enablement and the selected supported profile on native Rust and WASM without serializing measured values.

#### Scenario: Reopen a selection

- **WHEN** a composer changes profile, disables metering, saves, then undoes and redoes
- **THEN** enablement and the original profile are independently restorable. Reload selects the saved settings and other mixer data remains intact

#### Scenario: Invalid preference

- **WHEN** a caller proposes an unsupported profile or uses an obsolete document revision
- **THEN** the complete edit is rejected and the previous settings and history remain intact

### Requirement: Resolve editable Score automation owners

The portable editor SHALL expose the same ordered, owner-qualified parameters in native and WASM projections with current eligibility, metadata, effective resolution, fixed value, curve, points and layer assignment. Commands MUST validate the document, revision, owner, parameter and destination before changing anything.

#### Scenario: Resolve two inserts with the same caption

- **WHEN** two effects named Gain have independent parameters and an insert moves before an older command arrives
- **THEN** the old command fails without a revision or history change and refreshed targets preserve the identity of each effect

#### Scenario: Multiple references and a moved send

- **WHEN** a clear would disable a parameter still owned by a different layer or an ID resolves to multiple owners
- **THEN** it fails atomically, and assigning a uniquely resolved parameter can consolidate duplicate layer references with an exact inverse
- **AND** a linked send moved outside a Track's target scope stays identifiable and removable without becoming a missing target or silently changing owner

#### Scenario: Respect layer scope

- **WHEN** a caller inspects SoundObject, Track and Pattern rows
- **THEN** SoundObject rows offer eligible arrangement and mixer targets, each Track offers its own enabled instrument and associated source controls, and Pattern rows cannot take an assignment
- **AND** an unrelated Track target, ambiguous owner or forged field is rejected without mutation

### Requirement: Assign and restore a Score automation line

Each successful assignment change SHALL publish one named, reversible edit with at most one layer reference for the affected parameter. Unchanged and rejected requests MUST preserve revision, redo and saved state. Manual control edits MUST respect enabled automation.

#### Scenario: Assign an unused parameter and move the line

- **WHEN** a user enables an empty line on a nested layer and later moves it to another eligible layer
- **THEN** the initial line starts at beat zero with the bounded fixed value and destination palette color, the move selects the line and preserves its data, and the old layer no longer refers to it
- **AND** undo and redo restore both lists, selections, enablement, color and points, including across a savepoint

#### Scenario: Start from a manual mixer value

- **WHEN** a channel without a saved parameter is set to −12 dB and then assigned for the first time
- **THEN** the seeded line starts at −12 dB and that value survives save and reopen
- **AND** unassigning, changing the manual value and assigning again preserves existing points and the correct independent manual value through undo and redo

#### Scenario: Reassign using the layer menu

- **WHEN** a custom-colored line already belongs to a different layer and the destination chooser submits an assignment
- **THEN** the line keeps its previous enablement, retains any existing points and takes the destination palette color, and undo restores the original color and membership

#### Scenario: Clear and clean up separately

- **WHEN** a layer contains present, unavailable and missing targets and the user requests cleanup
- **THEN** only proven missing references are removed and selection remains valid
- **AND** removing a resolved assignment or clearing the layer disables the affected automation without erasing curves or fixed values
- **AND** a later destructive Mixer command cannot silently discard the retained points, which remain available for reassignment

#### Scenario: Change line metadata

- **WHEN** a user selects another assigned line or changes its color, saves, reopens and later reverses the edit in the original session
- **THEN** canonical selection and color follow each version, and competing manual writes to an automated value cannot replace the line

### Requirement: Reversible automation point edits

Native and WASM document operations SHALL address one assigned parameter by its owner, layer, and captured revision. They SHALL validate insertion, movement, removal and selected-range edits before publication. An operation SHALL preserve valid ordered equal-time transitions, exact resolution, and untouched parameter metadata.

#### Scenario: Edit a quantized line

- **WHEN** an eligible point is inserted or moved with a value between steps
- **THEN** the authored value follows the parameter's exact quantization and bounds, the ordered curve survives save and reopen, and one undo and redo restore the respective curves

#### Scenario: Preserve automation outside a selected span

- **WHEN** a valid single-line range is moved or scaled
- **THEN** the operation publishes only if boundary anchors preserve the evaluated outside curve through canonical save and reload. An unrepresentable transform leaves the line, history and playback preparation unchanged.

#### Scenario: Reject an obsolete point edit

- **WHEN** a request names an obsolete revision or owner, an invalid value, an invalid point order, or removal of the first point
- **THEN** it changes no project field, history entry or prepared playback state

#### Scenario: Audition the committed edit

- **WHEN** a composer commits or undoes a point change and explicitly replays or renders
- **THEN** the new preparation and generated output use the current canonical line

### Requirement: Atomic automation range and placement transformations

Native and WASM document operations SHALL move or scale ordered automation segments across eligible Score rows together with explicitly included SoundObjects and audio clips. They SHALL validate every row, target, boundary and new coordinate before publication. Moves SHALL apply a common delta within the nonnegative time domain. Scaling SHALL transform both edges of fully included placements and reject selected placements that cross the range boundary.

#### Scenario: Move a mixed selection

- **WHEN** a valid range move includes curves and explicitly selected clips or SoundObjects on eligible rows
- **THEN** the affected values and placements move together, retaining runtime keys, clip interleaving and authored timebases, and one undo and redo restore them together

#### Scenario: Protect the curve outside a range

- **WHEN** a move or scale changes several lines with discontinuities at their boundaries
- **THEN** the transform publishes only if the candidate preserves the evaluated outside shape through canonical save and reload. If one line cannot represent its anchors, the entire operation is rejected.

#### Scenario: Reject a joint edit before publication

- **WHEN** one member is stale, a selected placement straddles a scale edge, or a transformed clip cannot represent its new timing including its derived duration
- **THEN** no curve, placement, history or prepared playback state changes

#### Scenario: Replay committed timing

- **WHEN** a valid range operation or its history replay changes authored timing
- **THEN** explicit replay or render prepares output from the newly committed curves and placements

### Requirement: Reconcile a supported future note edit

A future note move and its undo or redo SHALL qualify for live reconciliation only on a verified scheduled session with unchanged dependencies and a safe adoption boundary. The project MUST retain each committed change independently of the sounding revision.

#### Scenario: Edit and undo before the onset

- **WHEN** a supported note move, undo and redo are each applied before the affected onset
- **THEN** each accepted revision updates the pending attack exactly once, preserves unrelated sounding voices and follows normal history, saved state and note identity

#### Scenario: A revision cannot be applied in time

- **WHEN** preparation misses the safe window before submission or the engine definitively rejects an active candidate
- **THEN** the previous accepted performance remains identified and audible, the requested edit remains saveable, and the desktop distinguishes requested and applied versions with a recovery action
- **AND** an incompatible edit outside the live contract is saved, playback continues and a notice says that it is heard on the next Play

#### Scenario: An onset passes in transit

- **WHEN** a revision reaches the engine but application before both old and new onsets in the same pass cannot be confirmed
- **THEN** the desktop reports a late or uncertain transition, retains the committed project and retires the run before explicit replay without claiming uninterrupted adoption

### Requirement: Edit project opcode text independently of overloads

The document SHALL expose project UDOs in authored order with distinct runtime identities and let native Rust and WASM callers replace code, comments or both on one identified definition through a single reversible operation.

#### Scenario: Edit the second overload

- **WHEN** a caller edits the second of two same-name definitions with a current document, revision and key
- **THEN** only the supplied fields of that definition change and the original signatures, order, first definition and embedded resources survive save and reload
- **AND** undo and redo restore exact text and identities, and generation uses the committed definition on explicit replay

#### Scenario: Protect a pending branch

- **WHEN** a request is stale, foreign, empty, malformed, contains invalid XML text or names a missing key
- **THEN** the caller receives a diagnostic without changing the document, revision, history or playback
- **AND** an identical valid replacement reports no change and preserves redo

### Requirement: Project UDO definitions and order

The portable document SHALL support adding, editing, duplicating, reordering and removing project UDOs by stable identity on native and WASM.

#### Scenario: Copy and replay

- **WHEN** the second of two overloads is duplicated and moved then removed and restored
- **THEN** the copy has an independent key, replay restores that key and the original order and authored text survive reload

#### Scenario: Reject unsafe definition changes

- **WHEN** an edit is stale, malformed or would break known references
- **THEN** the project, history, revision and redo authority remain unchanged

### Requirement: Reversible UDO declaration conversion

The project SHALL convert supported Classic and Modern UDO declarations by key while retaining their callable signature, body semantics and comments on native and WASM.

#### Scenario: Convert and replay

- **WHEN** a Classic UDO with a supported xin line is converted to Modern
- **THEN** the arguments appear in its declaration and undo restores the exact original definition and key

#### Scenario: Preserve an unsupported definition

- **WHEN** a conversion would lose a default or ambiguous input binding
- **THEN** the command reports a diagnostic and leaves the document and history unchanged

### Requirement: Instrument-local UDO authoring

The portable document SHALL edit local UDOs on supported Generic and BSB assignments with stable owner and definition identities, guarded references and reversible publication.

#### Scenario: Copy an instrument

- **WHEN** a composer edits a UDO on a copied assignment and replays the edit
- **THEN** the source, other assignments and project UDOs retain their own definitions and compilation resolves the correct local calls

#### Scenario: Reject a mismatched key

- **WHEN** a caller supplies a stale document revision or another assignment’s definition key
- **THEN** the document, history and active snapshot remain unchanged

### Requirement: Effect instance UDO batches

The portable Mixer SHALL validate embedded UDO changes inside one reversible effect transaction without retargeting another effect or changing its bindings.

#### Scenario: Reject one step

- **WHEN** a later edit is invalid or refers to another instance
- **THEN** the whole batch fails without changing the document or replay authority

#### Scenario: Replay after a move

- **WHEN** a changed effect is reordered and the edits are undone and redone
- **THEN** the same instance and its authored definitions are restored

### Requirement: Portable UDO exchange

The document SHALL import validated definitions atomically with distinct keys, export standalone Blue XML and Csound declarations, and preserve overloads and replay authority.

#### Scenario: Partial input

- **WHEN** a malformed or stale batch follows a valid definition
- **THEN** the destination and history remain unchanged

#### Scenario: Import overloads

- **WHEN** two supported declarations of one name have different inputs
- **THEN** insertion preserves order and both signatures through undo, redo and reload

### Requirement: Reversible score structure authoring

The project SHALL preserve identity, references and history when creating score objects, groups and layers or moving or removing eligible layers and groups.

#### Scenario: Create nested objects

- **WHEN** a composer adds a PianoRoll, PatternObject or PolyObject to an eligible layer
- **THEN** the new subtree has fresh keys, is editable and reopens with its authored data

#### Scenario: Replay structural history

- **WHEN** a composer changes the order of two groups, removes an eligible layer and undoes both actions
- **THEN** the original keys, order and contents return

#### Scenario: Reject stale changes

- **WHEN** a target has moved or a removal would break a protected link
- **THEN** the operation fails without changing the document or history

### Requirement: Shared project SoundObject operations

The project SHALL distinguish linked Instances and independent SoundObjects, preserve identity across history, and reject unsafe deletion of referenced definitions.

#### Scenario: Insert from a definition

- **WHEN** the composer requests a linked placement or separate copy
- **THEN** the resulting placement has the requested link semantics across undo, redo and reload

#### Scenario: Protect references

- **WHEN** the composer edits or removes a shared definition
- **THEN** all linked placements follow a valid edit and removing a referenced definition is rejected atomically

### Requirement: Reversible BlueSynthBuilder creation and conversion

The portable document SHALL create a default BlueSynthBuilder and convert a GenericInstrument without replacing the assignment or losing its text, UDOs, gates or routes.

#### Scenario: Create and replay

- **WHEN** a default builder is added and the edit is undone and redone
- **THEN** its identifiers and default fields survive replay and XML reload

#### Scenario: Convert and protect

- **WHEN** conversion targets an existing GenericInstrument
- **THEN** the document preserves its identity and contents and rejects repeat conversion without a history change

### Requirement: Reversible instrument replacement

The portable document SHALL support replacing an eligible instrument with a default GenericInstrument while preserving assignment identity and rejecting broken references.

#### Scenario: Restore previous content

- **WHEN** replacement is undone
- **THEN** the prior instrument, embedded opcode targets and assignment state return exactly

#### Scenario: Reject unsafe changes

- **WHEN** an operation would orphan a dependency
- **THEN** the project, revision and history remain unchanged

#### Scenario: Independent imported definitions

- **WHEN** an imported instrument is inserted after a stable row
- **THEN** it receives a fresh numeric ID and runtime targets and the operation refuses to retarget an existing UDO call

### Requirement: BlueX7 voice authoring

Native Rust and WASM SHALL allow assignment-scoped BlueX7 creation, editing and SysEx import through reversible operations.

#### Scenario: Edit and replay

- **WHEN** a voice changes and the edit is undone and redone
- **THEN** the same assignment retains its parameter bindings and the committed voice survives canonical reload

#### Scenario: Reject an invalid edit

- **WHEN** a voice request targets stale or invalid data
- **THEN** no part of the edit is published and history is preserved

### Requirement: Script instrument authoring

The portable project SHALL support Python and JavaScript assignment creation, source editing and standalone transfer without running the source.

#### Scenario: Revise a script

- **WHEN** an instrument is edited, undone and redone
- **THEN** the stable assignment and its local code survive canonical reload

#### Scenario: Reject invalid input

- **WHEN** an incompatible resource is imported
- **THEN** the existing instrument and history are unchanged

### Requirement: Project code fields

The portable document SHALL edit project orchestra, score and tables independently through reversible validated edits.

#### Scenario: Author code

- **WHEN** a field changes and the project is saved and reopened
- **THEN** the field keeps its text, independent instrument fields and CSD section ordering

#### Scenario: Reject stale updates

- **WHEN** a request uses an earlier project revision
- **THEN** the document, saved state and redo remain unchanged

### Requirement: Project property edits

The document SHALL support validated reversible project settings without altering machine preferences or unrelated authored fields.

#### Scenario: Change render settings

- **WHEN** a valid settings update commits and is saved
- **THEN** a reload retains the fields and applicable CSD header values

#### Scenario: Keep old data

- **WHEN** a user edits an unrelated property
- **THEN** unchanged historical values and optional field presence survive

### Requirement: Project timing edits

The document SHALL support validated tempo and meter changes with stable placement identity and reversible timing.

#### Scenario: Meter changes

- **WHEN** an authored meter is changed
- **THEN** existing beat positions remain stable and undo restores the authored timing

#### Scenario: Performed time

- **WHEN** tempo points are edited and reloaded
- **THEN** the chosen curves and enabled state determine performed time

#### Scenario: Invalid timing

- **WHEN** an edit has malformed entries or an expired target
- **THEN** no partial timing or history changes are published

### Requirement: Clip grid authoring contract

The project SHALL support clip grid authoring with validated project identities. Use Track order and stable scene and bin identities, keep selection and drafts local and publish one command through ProjectHistory. Adding a Track uses the existing Score operation. Use Score editors and explicit transfers for other payload editing. Keep launching separate.

#### Scenario: Apply clip grid authoring

- **WHEN** a composer edits a bin or reorders scenes
- **THEN** the revised grid survives save and reload and undo restores the prior contents and identities

#### Scenario: Reject stale clip grid authoring actions

- **WHEN** an old target or invalid draft is submitted
- **THEN** the project and redo branch remain intact

### Requirement: Clip transfers contract

The project SHALL support clip transfers with validated project identities. Resolve the source and target at commit. Use independent copies with new identities and one atomic history entry per transfer. Preserve intentional references and isolate SQLite writes. Cancel stale drags and previews on replacement.

#### Scenario: Apply clip transfers

- **WHEN** a composer confirms a supported transfer
- **THEN** the independent destination survives save and undo removes the complete transfer

#### Scenario: Reject stale clip transfers actions

- **WHEN** a scene pass collides with authored material or the target changes
- **THEN** no partial placement or displaced material is published

### Requirement: Editable MIDI input mappings

The document SHALL prepare revision-bound changes to key and velocity mappings, constants and tuning, and derive numeric note fields without host access.

#### Scenario: Apply a scale

- **WHEN** a valid replacement tuning is submitted and undone
- **THEN** the original mapping and scale are restored without changing Score content

#### Scenario: Stale mapping

- **WHEN** a patch targets an earlier revision
- **THEN** the document rejects it without releasing the redo branch

### Requirement: Blue Live authoring and trigger preparation

The project SHALL apply validated Live edits through history and prepare immutable revision-bound note batches for supported cells. A supported cell is any acyclic sound object that generates notes and whose runtimes are authorized. Preparation MUST NOT change the project.

#### Scenario: Paste an authored score

- **WHEN** a copied GenericScore is pasted into an empty slot
- **THEN** it receives a new ID and no enabled or trigger bindings

#### Scenario: Prepare a performance

- **WHEN** a requested cell is incompatible with the installed voice profile
- **THEN** preparation rejects the entire batch without publishing notes

#### Scenario: Generated cell

- **WHEN** a pattern, piano roll, JMask, tracker, PolyObject or Instance cell with note processors is triggered
- **THEN** its notes match Electron for the same tempo

#### Scenario: Unseeded random generation

- **WHEN** a cell uses an unseeded random processor or JMask draw
- **THEN** the caller's seed for the batch decides its values, and a host supplies a new seed for every batch

#### Scenario: Lexical names in a repeated JavaScript cell

- **WHEN** a cell with top-level `const`, `let` or `class` runs again in the same session
- **THEN** it succeeds, and its `var`, function and undeclared names persist

#### Scenario: Script without permission

- **WHEN** a batch contains a script cell, directly or nested, whose runtime is not authorized
- **THEN** the batch is refused with a message and no script starts

#### Scenario: Authorized script

- **WHEN** the runtime of a script cell is authorized
- **THEN** the script runs in a bounded session and its notes join the batch, or an error rejects the whole batch

### Requirement: Typed JMask controls

Blue SHALL edit typed JMask generators and modifiers as one validated history operation.

#### Scenario: Change

- **WHEN** a valid parameter edit commits
- **THEN** the edited field survives save and can be undone

#### Scenario: Reject

- **WHEN** a draft contains an invalid setting
- **THEN** no partial parameter edit reaches the project

#### Scenario: Growth beyond the XML budget

- **WHEN** a generator would exceed project XML depth or node limits
- **THEN** publication fails and the previous state and redo remain available

### Requirement: Placement-owned Machine BSB operations

Blue SHALL apply interface and preset edits atomically to one Machine through typed project history. An automated value gesture requires an explicit normalized phase.

#### Scenario: Coincident points

- **WHEN** a control writes at a phase containing multiple points
- **THEN** the last point takes the constrained value and earlier points remain unchanged

#### Scenario: Invalid gesture

- **WHEN** a phase is out of range or supplied for a structural edit
- **THEN** the document, revision and history remain unchanged

#### Scenario: Independent authoring flags

- **WHEN** a user toggles Interface Edit Mode
- **THEN** history and XML preserve the graphic interface flag without changing Edit Code

### Requirement: Private Machine opcode authoring

Blue SHALL allow editing the private opcode collection of an editable Machine through typed history and the UDO tab.

#### Scenario: Edit code off

- **WHEN** a Machine is locked
- **THEN** private opcode edits are unavailable

#### Scenario: Same names

- **WHEN** two Machines have private definitions with the same name
- **THEN** an edit changes only the addressed collection

#### Scenario: Invalid operation

- **WHEN** the source placement changed or an edit failed
- **THEN** the project is unchanged

### Requirement: Save a named processor chain separately

Blue SHALL save a nonempty valid processor draft as a named preset with independent undo and redo without publishing that draft to the attached chain.

#### Scenario: Cancel after Save As

- **WHEN** a user saves a preset and cancels the containing dialog
- **THEN** the preset remains available, the attached chain remains unchanged and undo restores the previous preset

### Requirement: SoundObject selection geometry and measurement

Blue SHALL support shift, reverse, alignment, Follow the Leader and grouping on compatible SoundObject selections, and set subjective duration from validated objective measurements.

#### Scenario: Mixed selection

- **WHEN** several compatible placements move together
- **THEN** their content and stable keys survive the move and its inverse

#### Scenario: Measurement failure

- **WHEN** any selected object cannot yield a finite positive duration without a missing dependency
- **THEN** the whole measurement fails without publishing an edit

#### Scenario: Unchanged measurement

- **WHEN** all durations already match
- **THEN** history and redo remain intact

### Requirement: SoundObject clipboard replacement and grouped paste

Blue SHALL support replacement from a single SoundObject in the clipboard and paste multiple compatible entries as one PolyObject.

#### Scenario: Single buffer entry

- **WHEN** one entry replaces several valid targets
- **THEN** all destinations retain their timing with independent replacement branches in one undo step

#### Scenario: Grouped paste

- **WHEN** the source rows have a gap
- **THEN** the pasted group preserves that gap and relative starts

#### Scenario: Invalid payload

- **WHEN** the destination does not accept the content or an identity reference cannot be resolved
- **THEN** no existing object is removed

### Requirement: Arrangement additions and transfer destinations

Blue SHALL preserve the observed assignment order, numbering, identity and reference rules when adding, pasting or importing into the Orchestra.

#### Scenario: No available slot

- **WHEN** a paste requires a numeric ID between contiguous assignments
- **THEN** the operation fails without changing the destination or clipboard

#### Scenario: Import at an anchor

- **WHEN** a valid import targets an existing row
- **THEN** the new row has an independent identity and undo restores the previous order

### Requirement: Specialized instrument editing and library round trips

Blue SHALL verify Generic, BlueSynthBuilder, BlueX7, Python and JavaScript instruments through their respective editing and resource transfer paths.

#### Scenario: Independent paste

- **WHEN** a rich resource transfers to another owner
- **THEN** the source stays unchanged and copied identities and references remain valid

#### Scenario: Rejected transfer

- **WHEN** a destination constraint fails
- **THEN** the arrangement and prior history remain recoverable

### Requirement: Independent XY axis edits

Blue SHALL provide additive typed setX and setY operations with one value and a widget key, keeping setXy for paired pointer gestures.

#### Scenario: Automated peer

- **WHEN** a Y change arrives with X between two automation points
- **THEN** the X curve and saved widget remain unchanged

#### Scenario: Manual peer

- **WHEN** a change targets the opposite axis of a manual parameter with a divergent fixed value
- **THEN** the original parameter still has its authored value

### Requirement: Atomic score selection freeze and restoration

Blue SHALL apply one reversible operation for a selection of distinct eligible placements using the same document, revision and history state.

#### Scenario: Mixed actions

- **WHEN** the selection contains frozen and eligible unfrozen objects
- **THEN** each object toggles once and one undo restores the selection contents

#### Scenario: Invalid target

- **WHEN** any target is duplicated, stale or unsupported
- **THEN** the entire operation fails without a partial replacement

### Requirement: Reversible BSB slider-bank counts

Blue SHALL support typed, reversible count edits for both slider-bank orientations in the Interface designer.

#### Scenario: Scoped operation and verification

- **WHEN** a bank count changes without losing an authored preset, assigned automation or a referenced replacement
- **THEN** the new size appears under the existing layout rules, surviving members keep their identities, and undo and redo restore the complete state

### Requirement: Audio-mode Track creation with linked mixer provisioning

When a project uses Audio track mute/solo mode, adding a Track group or Track layer SHALL atomically provision its linked mixer channel list (if absent) and default mixer channel, regardless of whether the mixer is enabled, with exact undo and redo identity parity.

#### Scenario: Add Track group and Track layer in Audio mode with mixer enabled or bypassed

- **WHEN** a composer adds a Track layer group or adds a Track layer to a linked Track group while `trackLayerMuteSoloMode` is `audio`, with `mixer.enabled` either `true` or `false`
- **THEN** the project creates the Track group or layer together with its linked `channelList` (when creating the group) and a linked `channel` whose authored name is empty, output is `Master`, defaults match `Channel::default()`, and parameter IDs are globally unique
- **AND** grouped Track source channels remain strictly ahead of flat Orchestra source channels and all existing group ranges remain intact
- **AND** XML reload round-trips identically, CSD generation succeeds, and the mixer snapshot exposes the new strips with matching `group_association` and `association`

#### Scenario: Add Track layer to an existing unlinked Track group in Audio mode

- **WHEN** a composer adds a Track layer to an existing Track group that does not yet have a matching mixer `channelList` in Audio mode
- **THEN** the project creates both the missing `channelList` (with the group's name and association) and the new Track's linked `channel`
- **AND** undoing the addition removes both the Track layer and the newly created `channelList` back to the exact prior XML

#### Scenario: Exact undo, redo, and linked control synchronization

- **WHEN** a composer commits an Audio-mode Track group or layer addition, renames or gates it, or undoes and redoes the addition
- **THEN** undo restores the exact prior XML without leaving orphan mixer entries, while redo restores the exact `GroupKey`, `LayerKey`, `MixerChannel` ID, and five parameter `uniqueId`s
- **AND** renaming the group syncs both Score and Mixer names, renaming the Track syncs both names, and muting/soloing the Track updates the linked Mixer channel when the mixer is enabled

#### Scenario: Atomic rejection on ambiguous mixer association

- **WHEN** an Audio-mode Track layer addition targets a group whose association matches multiple mixer channel lists or conflicts with an existing mixer association
- **THEN** the operation fails with `EditError::InvalidMixerGroupAssociation` without altering project XML, revision, identities, or history

#### Scenario: Event mode and linked deletion rules remain unchanged

- **WHEN** a composer creates a Track group or layer in Event mode, or removes a linked Track group or layer
- **THEN** creation in Event mode does not modify the mixer or CSD output
- **AND** removal also removes the linked channel list or channel in the same history step, and undo restores both with their identities, effects, Sends and automation

### Requirement: Dropdown item and line definition edits

The model SHALL edit BlueSynthBuilder dropdown items and Line Object lines through typed, undoable operations that store the same result as Electron and always reopen.

#### Scenario: Edit dropdown items

- **WHEN** an author adds, renames, changes, moves or removes a dropdown item
- **THEN** the item list matches Electron's for the same steps, the selected item keeps its identity and undo and redo restore each step

#### Scenario: Edit lines

- **WHEN** an author adds, renames, recolors, moves or removes a line, or changes its range or linked ends
- **THEN** XML and generated Csound match Electron's for the same final lines after save and reopen

#### Scenario: Narrow a line range

- **WHEN** a new range excludes existing points of a line
- **THEN** those points move to the nearest limit and the line stays editable

#### Scenario: Disabled automation

- **WHEN** an author removes an item from a dropdown whose automation is disabled
- **THEN** the stored curve does not prevent the removal

#### Scenario: Reference in use

- **WHEN** an edit would remove a line name or item that Csound code, a preset or automation still uses
- **THEN** the edit is refused with the reason and nothing changes

#### Scenario: Stale row

- **WHEN** an edit addresses an item or line that no longer matches
- **THEN** it is refused without changing another entry

### Requirement: Automated parameters in instrument transfers

Copying a BlueSynthBuilder instrument to a library and inserting it into a project SHALL keep each parameter's automation curve, points and enabled state under fresh project identities.

#### Scenario: Insert an automated instrument

- **WHEN** a library instrument with enabled automation is inserted into an arrangement
- **THEN** the inserted parameters have the same curves, generate the same automation in disk and realtime CSD and stay independent of the library copy

#### Scenario: Paste as a Machine

- **WHEN** the same instrument becomes a Machine
- **THEN** its automation is disabled and flat, as in Electron

### Requirement: Assign a library instrument to a Track

The project SHALL set a detached copy of a library instrument on a Track as one reversible operation.

#### Scenario: Replace an instrument

- **WHEN** a library instrument is assigned to a Track that has one
- **THEN** the copy replaces it, later library edits do not affect it and undo restores the previous instrument with its identity

#### Scenario: Unsupported kind

- **WHEN** the Track cannot represent the instrument
- **THEN** the operation is refused before any change

### Requirement: Mixer channel for each instrument

An Orchestra edit MUST leave each instrument ID with exactly one linked source channel. The channel MUST change in the same history step as the instrument. Opening a project MUST NOT change its channels.

#### Scenario: Add, paste or import

- **WHEN** an instrument is added, pasted, duplicated or imported
- **THEN** it has a new channel with default values that is routed to Master, and one undo removes both

#### Scenario: Renumber

- **WHEN** the ID of an instrument changes
- **THEN** its channel follows with its level, effects, Sends and automation

#### Scenario: Rename

- **WHEN** an instrument is renamed
- **THEN** its channel follows if it still has the old instrument name, and keeps a name that the user chose

#### Scenario: Remove and undo

- **WHEN** an instrument is removed and the removal is undone
- **THEN** its channel is removed with it and returns with the same identity, effects, Sends and automation

#### Scenario: Shared ID

- **WHEN** one of two instruments with the same ID is removed
- **THEN** their channel stays

#### Scenario: Channel written by Blue 2

- **WHEN** an existing channel has no association and its name is the ID of an instrument
- **THEN** the next Orchestra edit links it and keeps its settings

#### Scenario: Channel without an instrument

- **WHEN** a file contains a channel that matches no instrument
- **THEN** Orchestra edits keep it with its settings, and it never blocks an instrument ID

#### Scenario: Edit while playing

- **WHEN** an instrument or Track is added, renumbered, renamed or removed while the project plays
- **THEN** playback continues, the Mixer controls of the channels in the pass keep working, and the edit is heard at the next Play

### Requirement: Mixer edits during playback

A Mixer edit MUST NOT stop a healthy pass. Untrusted playback state MUST retire the pass while preserving the edit. An edit that the running pass cannot take MUST be saved for the next Play with a notice, and the other controls MUST stay live.

#### Scenario: Change that needs another Mixer layout

- **WHEN** during a healthy pass a composer adds, moves, duplicates, edits or removes an effect or Send, or changes an output or a Send destination that the pass cannot change live
- **THEN** playback continues, a notice says that the change is heard at the next Play, and faders, Mute, Solo and the controls of the remaining effects still work

#### Scenario: Undo during playback

- **WHEN** such an edit is undone during the same pass
- **THEN** the controls it affected are live again

### Requirement: Mixer defaults of a new project

A new project MUST start with panning on, a pan law of -3 dB, no off-center boost, Track Mute and Solo in `audio` mode and a linked channel for its first Track. Mixer Enabled MUST follow Program Settings.

#### Scenario: New project with default settings

- **WHEN** a composer creates a project and adds an instrument
- **THEN** the Mixer is on with panning, and shows a strip for the Track and one for the instrument, both routed to Master

### Requirement: Track instrument edits

Creating, clearing and editing the instrument of a Track MUST be typed operations on the Track's stable identity with exact undo and redo.

#### Scenario: Replace and undo

- **WHEN** a new instrument replaces a Track's instrument and the edit is undone
- **THEN** the earlier instrument returns with its identity, contents and automation

#### Scenario: Missing Track

- **WHEN** an edit names a Track or instrument that no longer exists
- **THEN** the project does not change

### Requirement: Atomic layer removal and nested structure

The document SHALL validate complete structural edits against stable owners, preserve surviving keys and restore removed descendants and links in one inverse.

#### Scenario: Protected range

- **WHEN** any targeted descendant or linked resource prevents removal
- **THEN** the entire operation fails without changing keys, content, revision or redo

#### Scenario: Empty groups

- **WHEN** confirmed removal empties two eligible root groups
- **THEN** the explicit keep or remove choice applies atomically and undo restores both groups, their children and original order

#### Scenario: Nested move

- **WHEN** two successive siblings are pushed inside a nested owner
- **THEN** their order and placement references survive commit, undo and redo

### Requirement: Apply a layer color to immediate items

The command SHALL update only differing colors of directly targeted items on the clicked row or its single Pattern source, in one reversible operation.

#### Scenario: Nested content and other selected rows

- **WHEN** a clicked layer contains a PolyObject and another layer is selected
- **THEN** the PolyObject itself can change color while its descendants and the other layer remain unchanged

#### Scenario: No changes or unsupported target

- **WHEN** all colors already match or the final differing target is unsupported
- **THEN** matching colors produce a no-op and an unsupported target rejects the entire batch, preserving all colors, revision and redo

### Requirement: Batch layer heights and group defaults

A height operation SHALL validate all keys and values before publishing one reversible change, preserving the exact stored representation on undo.

#### Scenario: Explicit default

- **WHEN** a new group preset is chosen
- **THEN** existing heights stay unchanged, new rows use the preset and Apply Default resets all eligible rows in one step

#### Scenario: Rejected custom value

- **WHEN** a height is fractional, outside 22–660 or targets a missing row
- **THEN** the document, revision and history remain unchanged

#### Scenario: Same height

- **WHEN** a command repeats the same stored values
- **THEN** no undo step is added and redo remains available

### Requirement: Pattern layer cell writes and beat length

The document SHALL apply validated cell batches and positive integer group beat lengths as separate reversible operations.

#### Scenario: Repeated cells

- **WHEN** multiple valid writes address one cell
- **THEN** the last value wins, unchanged batches preserve redo and clearing absent cells does not extend data

#### Scenario: Bad target

- **WHEN** a batch contains a stale key or overflowing index
- **THEN** all writes are rejected before allocation or publication

#### Scenario: Timing and persistence

- **WHEN** a length changes and the project is saved and reopened
- **THEN** the edit preserves runtime keys, reload preserves the authored sources and active indices, XML retains canonical 16-cell blocks through the last active cell and generated events follow the new spacing

#### Scenario: Length validation

- **WHEN** XML omits patternBeatsLength
- **THEN** length defaults to 4, while an explicit malformed, nonpositive or above-2147483647 value fails loading and invalid edits leave the previous document unchanged

#### Scenario: Empty row storage

- **WHEN** the last active cell is cleared
- **THEN** patternData serializes exactly 16 zero bits and remains canonical on reload

### Requirement: Address a PatternObject grid inside a Pattern row

A Pattern row source operation SHALL validate the owning row and direct PatternObject key together before editing the grid through project history.

#### Scenario: Source edit isolation

- **WHEN** an inner cell edit is accepted and undone
- **THEN** only that source changes and its original grid returns with the row and outer pattern intact

#### Scenario: Stale source

- **WHEN** a row is replaced while its editor is open
- **THEN** the old edit is refused without changing either grid or history

### Requirement: Apply row color to a Frozen wrapper

The layer color action SHALL include the outer Frozen color without modifying the saved original or audio asset.

#### Scenario: Frozen wrapper color

- **WHEN** a clicked row contains a differing Frozen wrapper and ordinary sibling
- **THEN** one undoable edit applies the normalized layer color to both outer items only

#### Scenario: Untouched original

- **WHEN** the edited wrapper is unfrozen after saving and reopening
- **THEN** the original has its authored color and contents

#### Scenario: Atomic refusal

- **WHEN** the last differing item is still unsupported
- **THEN** no earlier wrapper changes and redo remains available

### Requirement: Bounded desktop project history

Each desktop project SHALL bound combined undo and redo by 200 complete actions and 64 MiB of estimated retained data. History metadata SHALL include the limits and current charges. Eviction SHALL discard complete oldest actions only, preserving reachable undo and redo order, independent savepoint identity and the Freeze filename high-water mark.

#### Scenario: Advance beyond a checkpoint

- **WHEN** a successful edit exceeds either retention limit
- **THEN** discard the oldest complete applied entries until both limits hold
- **AND** only the saved history token can become clean, even at the new undo floor
- **AND** a successful branch discards redo while no-op and rejected edits preserve it

#### Scenario: A single action cannot fit

- **WHEN** one proposed action exceeds the byte budget
- **THEN** leave the project, drafts, recovery data, existing history and playback untouched unless the user explicitly approves resetting that project's history for this edit
- **AND** default to cancellation, refuse unattended writes and reject stale consent
- **AND** on approved publication advance the revision, preserve dirty-state accuracy and clear both stacks without retaining the oversized inverse

#### Scenario: Retain both directions

- **WHEN** undo exchanges a small inverse for a large redo record
- **THEN** count the retained redo including selection metadata against the same budget
- **AND** replay the same stable identities and restore the original selection when still reachable

#### Scenario: Protect the last usable undo after an XML rejection

- **WHEN** a save or current recovery attempt rejects the project's XML and another proposed edit would evict an older action or discard a redo branch
- **THEN** verify the proposed XML can reopen before publishing it
- **AND** if it cannot, preserve the previous document, undo and redo authority and saved file

#### Scenario: Repeat a permitted edit

- **WHEN** the user approves one oversized edit
- **THEN** require a fresh matching submission from the same project frame within 30 seconds and revalidate ownership, typed intent, targets and any Save As destination
- **AND** allow newly allocated IDs for the same creation request while rejecting a different target even if its authored content is identical
- **AND** refuse unattended editor settlement that could approve, prompt for or consume a reset

### Requirement: Reversible Score display settings

The project SHALL validate the two ruler formats, secondary visibility and an atomic SMPTE rate and counting mode before changing the display. Only 29.97 and 59.94 SHALL allow drop-frame counting.

#### Scenario: Change display without retiming

- **WHEN** a project switches from 24 fps to 29.97 fps drop-frame
- **THEN** both XML rate fields and the drop-frame flag agree through undo, redo and canonical reload
- **AND** object, marker, automation and media timing and generated CSD stay unchanged

#### Scenario: Reject a malformed pair

- **WHEN** a caller requests 25 fps drop-frame
- **THEN** the document, revision and history remain unchanged

#### Scenario: Keep a typed marker in the selected frame

- **WHEN** a composer enters `00:00:00:02` at 24 fps and saves and reopens the project
- **THEN** the TIME marker at 84 ms still displays frame 02
- **AND** ordinary marker drags and previously stored times keep their existing interpretation

### Requirement: Retained musical tempo edits

Timing edits SHALL preserve authored musical tempo positions and validate the resulting order before publication.

#### Scenario: Change a meter and revisit it

- **WHEN** the first meter changes from 4/4 to 7/8 for a point at bar 2 beat 1
- **THEN** its resolved beat moves from 4 to 3.5, its authored position remains unchanged and undo and redo restore the corresponding timing and geometry

#### Scenario: Preserve authored coordinates in beat-only edits

- **WHEN** an existing beat-only command changes BPM or curve while keeping each musical tempo position at the same beat
- **THEN** the original units and fields survive the edit and canonical reload

#### Scenario: Reject an ambiguous or invalid edit

- **WHEN** a beat-only replacement loses a musical position or a meter edit invalidates the position or its order
- **THEN** the command fails without changing XML, revision, history or geometry

### Requirement: Arrange interleaved Track entries

Blue SHALL support Shift, Follow the Leader, Reverse, Align Left, Align Center and Align Right on eligible Track SoundObjects and AudioClips in one reversible edit. Track selection geometry SHALL use the earliest start and latest occupied end across the selection. Shift MAY operate on one item. Other arrangements require at least two items.

#### Scenario: Reverse intervals across a Track

- **WHEN** an object at beat 1 lasting 1 beat and a clip at beat 5 lasting 3 beats are reversed
- **THEN** their starts become 7 and 1 respectively, preserving keys, authored placement units, source bounds, duration, row and slot order
- **AND** undo and redo restore each complete state

#### Scenario: Align according to the selected surface

- **WHEN** two Track SoundObjects with those same intervals are aligned to center
- **THEN** they begin at 4 and 3, while corresponding Score SoundObjects align to 3.5 and 2.5 and reverse to 5 and 1

#### Scenario: Preserve history on rejection

- **WHEN** a transform mixes Track and Score entries, repeats a key, uses stale targets or produces an invalid start
- **THEN** reject the entire operation without changing XML, revision, keys or available redo

#### Scenario: Pack tied starts

- **WHEN** Follow the Leader encounters equal starts
- **THEN** it uses stable row and authored slot order across both entry types and places each following entry at the preceding item’s resolved destination end, subject to its own authored time precision

#### Scenario: Cross a tempo change with a bounded Original

- **WHEN** Follow the Leader moves a one-second Original from a 60 BPM section into a 120 BPM plateau starting at its new location
- **THEN** the following item begins two beats after the clip starts and the excerpt retains the same source seconds
- **AND** Align and Reverse use the original selection intervals to calculate destinations without stretching the source

### Requirement: Replace selected Track audio from a single copy

The model SHALL validate the entire selection before replacing Track clips with independent copies and fresh identities in one undoable operation.

#### Scenario: Apply the captured command

- **WHEN** multiple Track audio targets receive one valid clip
- **THEN** each keeps its original slot and authored start, plain replacements keep target duration and excerpts keep donor duration, and undo restores exact keys and payloads

#### Scenario: Reject an incompatible target

- **WHEN** a selected SoundObject accompanies a Track AudioClip
- **THEN** audio replacement cannot replace only a subset and leaves the document and history intact

#### Scenario: Reject a destination whose authored duration changes meaning

- **WHEN** a plain donor would shorten a bounded destination because playback tempo differs from the project clock, or a target or result is empty or outside representable time
- **THEN** the entire submission fails and all existing keys, history and serialized data remain intact

### Requirement: Host-backed objective measurement of selected PolyObjects

Blue SHALL allow a native caller to prepare one reversible duration edit on an exact committed snapshot using a caller-authorized compile host. Ordinary selection patches SHALL remain host-free and accept only authored targets for this command.

#### Scenario: Measure selected placements together

- **WHEN** a mixed selection includes a PolyObject with an authorized script, muted and non-solo rows, a nonzero start and enclosing transformations
- **THEN** the model measures local note ends relative to that PolyObject, including tied duration and unmuted non-solo rows, preserves authored units, validates all destinations and swaps the values once

#### Scenario: Fail or cancel a measurement

- **WHEN** a member returns no notes, invalid bounds, a denied dependency or cancellation
- **THEN** publish no command, keep the previous history and redo branch, and never invoke an External command

#### Scenario: Submit and replay

- **WHEN** an authorized result is submitted, undone and redone
- **THEN** exact coordinates and stable placement keys follow one history entry without calling the host again, and an unchanged result produces no edit

#### Scenario: Reject another snapshot

- **WHEN** document, revision or history identity differs from the measured snapshot, including a divergent clone at the same revision
- **THEN** reject the entire operation before applying any value

### Requirement: Preserve musical durations in mixed meters

A meter replacement SHALL encode musical durations and repeat spans of arranged Score placements in their authored base using the onset meter when that representation preserves the original span. If the initial meter is needed to recover the same span, its encoding SHALL take priority over the previous spelling. An edit that cannot represent the original beat values SHALL fail atomically.

#### Scenario: A three-beat duration starts after a meter change

- **WHEN** a three-beat BBT duration at beat 3.75 is moved from a 4/4 map into 3/4 with 7/8 at bar two by replacing meters
- **THEN** the saved duration is one bar and zero additional beats and undo restores the authored fields
- **AND** with 4/4 instead at bar two the exact three-beat onset encoding is kept

#### Scenario: A repeat would need half a tick

- **WHEN** a repeat ending on an odd eighth-note tick cannot be represented on the destination quarter-note clock
- **THEN** the original map, coordinates, identities and available redo remain intact

### Requirement: Edit a direct PianoRoll source in a Pattern layer

The project document SHALL expose and edit a direct PianoRoll source by the pair of owning Pattern layer and source identities on native and WASM hosts. It SHALL retain the placed-roll target restrictions and apply the same roll validation and reversible operations.

#### Scenario: Edit one repeating phrase

- **WHEN** the second of two same-name rows with active steps zero and two receives a valid note move
- **THEN** only its local note changes, the note identity survives, both triggered occurrences reflect the change and the other row, outer trigger data, step length and source timing remain intact
- **AND** undo, redo and canonical reload reproduce the corresponding authored values and generated events

#### Scenario: Reject crossed owners

- **WHEN** a caller supplies a sibling row, a descendant inside a PolyObject, a non-roll, a foreign document, a stale revision or an embedded source via the placed-only API
- **THEN** the operation fails without changing content, runtime identities, revision or history

#### Scenario: Preserve redo

- **WHEN** a source edit is undone and an invalid edit or a no-op follows
- **THEN** the undone edit remains available for redo and the savepoint remains distinguishable from the monotonically advancing revision

### Requirement: Author a direct Clips bin PianoRoll

The portable model SHALL validate a Clips bin PianoRoll by document, revision, ClipsSlot (scene, group and Track IDs), expected clip ID and direct PianoRoll payload. A valid gesture SHALL preserve scene, group, Track, mode, duration, color, authored quantization and independent copies. An old command SHALL fail atomically after move or replacement.

#### Scenario: Edit the intended phrase

- **WHEN** the composer adds a note in the second of two identically named bin rolls and duplicates that clip
- **THEN** the two rolls initially have equivalent authored notes and distinct runtime identities, and moving the copied note affects only the copy

#### Scenario: Reject stale ownership

- **WHEN** the clip moves to another scene, its old slot is reused and a delayed resize arrives
- **THEN** neither roll changes and the user can reopen the moved clip at its new address

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged

### Requirement: Author a direct Blue Live cell PianoRoll

The portable model SHALL validate a Blue Live cell PianoRoll by document, revision, BlueLiveSlot (column and row), stable live object ID and direct PianoRoll payload. A valid gesture SHALL retain the Live object ID, slot, enablement, set membership, trigger assignments, tempo, repeat and Live Code. A stale coordinate or foreign cell ID SHALL fail atomically.

#### Scenario: Edit the intended phrase

- **WHEN** a disabled roll in a saved set receives a note while an enabled sibling has the same name
- **THEN** only the disabled cell's authored notes change and an explicit preparation by its ID sees the updated phrase

#### Scenario: Reject stale ownership

- **WHEN** a row insertion shifts the edited cell and the previous coordinates now hold an independent copy
- **THEN** the previous gesture fails, a fresh projection resolves the surviving ID and undo restores the original structure without aliasing the copy

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged

### Requirement: Author a direct Project SoundObject PianoRoll

The project publication path SHALL validate document, shared definition ID, revision and baseline canonical XML. The portable draft SHALL validate its captured target, draft generation and direct PianoRoll payload. The detached resource SHALL combine validated roll and common edits without losing project timing or authored fields. One accepted definition replacement SHALL update all linked Instances, retaining their own overrides and preserving detached copies.

#### Scenario: Edit the intended phrase

- **WHEN** two Instances share a roll and a third placement holds an independent copy, then the definition's note and name are saved together
- **THEN** the two Instances resolve the new phrase with original placement timing, the copy is independent and project undo and redo restore the corresponding values and references

#### Scenario: Reject stale ownership

- **WHEN** a different revision replaces a definition before its prior draft is published
- **THEN** the earlier publication is rejected with no writes, changes to project history or automatic retry

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged

### Requirement: Author a direct user library PianoRoll

The library owner SHALL bind a user library PianoRoll to the current store, item ID, expected node revision and mount request. The portable model SHALL require the corresponding opaque draft target, generation and direct standalone PianoRoll payload. A validated user resource SHALL preserve authored values through standalone reload. Its save path SHALL require the item revision and SHALL leave all open project histories untouched.

#### Scenario: Edit the intended phrase

- **WHEN** the user saves a phrase to the second of two same-name items, then copies it to a project and edits the library source again
- **THEN** only the second repository item receives the subsequent save, and its prior project transfer retains the earlier phrase

#### Scenario: Reject stale ownership

- **WHEN** another window publishes a newer revision after the draft opened
- **THEN** the older conditional update is rejected, its draft remains recoverable and no stale XML replaces the winning revision

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged

### Requirement: Detached BlueSynthBuilder opcode body preparation

The portable resource editor SHALL prepare changes to the bodies and comments of existing private opcodes together with supported root fields of one detached BlueSynthBuilder instrument as one validated replacement.

#### Scenario: Select one occurrence

- **WHEN** the second of two same-name definitions is edited alongside the instrument comment
- **THEN** canonical reload shows only the requested changes with original declaration order, signatures, styles, other comments, widget and parameter identities, bindings, automation and presets intact
- **AND** the original resource remains unchanged

#### Scenario: Reject an invalid combination

- **WHEN** a private edit is stale, repeated, unavailable for the owner, malformed or combined with an invalid root edit
- **THEN** preparation rejects the whole batch without exposing a partial replacement or mutating the original

### Requirement: Edit a nested user library BlueSynthBuilder knob

The library editor SHALL accept edits to uniquely identified, writable bound knobs in nested groups. The model SHALL validate the originating resource, target and value. The editor SHALL reject stale draft generations. The editor SHALL keep knob history local and publish the complete item only through its authenticated revision-checked library owner. Editing, saving and discarding SHALL leave open projects, playback and previously transferred copies unchanged.

#### Scenario: Adjust one nested knob

- **WHEN** a composer drags Freq in Voice → Controls through multiple values and releases on a valid value
- **THEN** the preview becomes one local undoable change to Freq and its fixed parameter
- **AND** undo and redo preserve pending instrument metadata and private opcode edits without sending live writes

#### Scenario: Reject an unsafe target

- **WHEN** a request targets a different resource, wrong control, ambiguous or automated binding, stale generation or invalid value
- **THEN** the source, draft, dirty state and redo remain unchanged

#### Scenario: Cancel or retire a preview

- **WHEN** Escape, focus loss, geometry change or switching to a same-name item interrupts a drag
- **THEN** the preview disappears without a history entry and a late release cannot edit either item

#### Scenario: Save one complete item

- **WHEN** the owner saves a changed knob with valid metadata and edited private opcode body and comments
- **THEN** a single conditional update advances only that item by one revision
- **AND** reopening retains the requested values, widget and parameter IDs, automation curves, nested layout, presets, dropdown references and other private definitions

#### Scenario: Preserve recoverable work

- **WHEN** the combined draft is invalid, another window wins the revision, the write is unconfirmed or Revert cannot reload the item
- **THEN** unresolved edits remain recoverable without a blind retry or partial publication
- **AND** cancelling a close preserves parked edits including a knob-only draft

#### Scenario: Return to the baseline

- **WHEN** the composer undoes the only knob change before saving
- **THEN** the item is clean, its stored bytes and revision stay unchanged and the local change remains redoable until the draft retires

#### Scenario: Transfer independent sounds

- **WHEN** an instrument is inserted before and after saving a new Freq value
- **THEN** the two project copies have independent widget and parameter identities and retain their respective frequencies through save, reload and generation
- **AND** recalling a linked preset on one copy leaves the other copy and user item unchanged

### Requirement: Detached effect opcode body preparation

The portable resource editor SHALL prepare changes to existing private effect UDO bodies and comments together with supported parent edits as one validated replacement, leaving the source immutable.

#### Scenario: Preserve unrelated effect data

- **WHEN** a private occurrence is edited in a list containing identical definitions and the result is reloaded
- **THEN** only the requested body and comments change, with original declaration order, names, signatures, styles, effect port counts, enabled state, widget and parameter identities, bindings and automation preserved
- **AND** explicitly supplied valid parent edits can be applied in the same replacement, including adding or clearing optional parent code

#### Scenario: Reject the entire replacement

- **WHEN** a batch includes a foreign or stale occurrence, a repeated target, invalid text, an instrument knob edit or an invalid parent port count
- **THEN** preparation rejects the batch without exposing partial changes or mutating the source

#### Scenario: Copy before and after a private edit

- **WHEN** typed Mixer operations insert the original effect before the fader and the edited version after it
- **THEN** the copies own distinct private definitions and undoing and redoing the second insertion restores the corresponding project states and runtime identities
- **AND** after project save and reload, realtime and disk CSD each call the correct body for each copy

### Requirement: Detached manual effect knob values

The portable resource editor SHALL prepare a single validated replacement from manual knob edits, supported parent fields and existing private opcode edits on the same immutable effect. Preparation SHALL leave the source intact.

#### Scenario: Change a bound value

- **WHEN** a valid change to a uniquely bound manual knob is saved and reloaded
- **THEN** the widget and fixed parameter carry the new value while identities, dormant line points, enabled state, port counts and unrelated authored content survive
- **AND** returning to the original displayed value alone produces no change even if the original fixed parameter differs

#### Scenario: Reject unsafe edits

- **WHEN** a request targets an automated, ambiguous, unbound or unsupported control, supplies an invalid value, repeats a target, uses an edit from another resource or includes invalid companion fields
- **THEN** preparation rejects the request without exposing a partial replacement

#### Scenario: Compare independent gain inserts

- **WHEN** a composer pastes a 0.25 gain before the fader, saves the library gain at 0.5 and pastes the saved version after the fader
- **THEN** the first copy retains its value and the copies have independent effect and parameter identities through project undo, redo and reload
- **AND** for a controlled linear stereo signal the second insertion halves the offline peak within PCM quantization tolerance while preserving pitch and trailing silence

### Requirement: Detached BlueX7 common voice edits

The portable resource editor SHALL prepare Algorithm, Key Transpose and Feedback changes on a detached BlueX7 instrument together with supported metadata as one validated replacement. It SHALL preserve the source and every unrelated authored field.

#### Scenario: Retain voice data through a combined edit

- **WHEN** a valid manual control change and a comment change are prepared and the resulting instrument is reloaded
- **THEN** the requested values survive with the original parameter identities, automation curves, operator settings, enabled state and post code
- **AND** submitting unchanged values alone produces no change

#### Scenario: Reject an unsafe combination

- **WHEN** a request includes a wrong resource kind, duplicate or unsupported target, invalid companion field, change to an automated value or integer outside Algorithm 1–32, stored transpose 0–48 or Feedback 0–7
- **THEN** preparation rejects the whole request without publishing a partial result

#### Scenario: Transfer two versions independently

- **WHEN** the original and revised saved voices are pasted into the same Orchestra
- **THEN** the assignments have independent parameter identities and undo and redo of the second paste preserve the first and restore the second with its own identities
- **AND** after project save and reload each assignment retains its settings and both realtime and disk CSD use the corresponding algorithm, transpose and feedback

### Requirement: Reversible TrackerObject Freeze

The model SHALL support a top-level TrackerObject in an otherwise eligible Freeze selection while retaining the original grid and placement identity.

#### Scenario: Isolate an offset grid

- **WHEN** an eligible grid is prepared beside a same-name sibling
- **THEN** only its events enter the isolated disk render, retaining internal timing relative to the selected placement
- **AND** stale or incompatible requests cannot swap the live placement

#### Scenario: Restore after reload

- **WHEN** a frozen grid is reopened and unfrozen without access to the WAV
- **THEN** the stored TrackerObject, cells and timing are restored at the wrapper's start
- **AND** a single undo or redo replays the corresponding complete selection change

### Requirement: Address a PatternObject in a Blue Live cell

Native and WASM documents SHALL validate document, revision, slot, Live object ID and direct PatternObject content together before publishing reversible grid edits.

#### Scenario: Preserve cell ownership

- **WHEN** a disabled PatternObject is edited next to an identically named enabled cell and saved and reopened
- **THEN** only the selected grid changes, retaining enablement, trigger assignments and saved sets
- **AND** undo and redo restore the authored rows and steps

#### Scenario: Reject a retired gesture

- **WHEN** a row shifts or a different cell replaces the selected object
- **THEN** a previous gesture cannot change either cell
- **AND** invalid batches and unchanged values preserve revision and redo

### Requirement: Direct literal Machine triggers in Blue Live

Blue SHALL prepare a direct Machine with Score output and literal Csound notes in a script-free Blue Live batch using enabled numbered Orchestra instruments. The batch SHALL preserve document identity and revision, use the usual managed note budget and leave authored cells unchanged.

#### Scenario: Select and repeat a literal cell

- **WHEN** a disabled direct Machine is triggered by ID, then enabled alongside other supported cells and repeated
- **THEN** selection prepares only that cell and the enabled batch follows column-major order
- **AND** the authored start and generated note times follow Live tempo without applying the root time behavior

#### Scenario: Resolve managed fields

- **WHEN** a literal Machine supplies quoted p-fields and a processor changes p1
- **THEN** quoted fields retain spaces and literal comment delimiters, and the authored p1 must be positive and numeric
- **AND** the processed p1 must name a nonempty enabled public numbered instrument from 1 through 32767, retaining its fractional instance suffix

#### Scenario: Keep the host and private voices isolated

- **WHEN** a requested Machine is nested, scripted, uses private output, names a generated voice or needs a host processor, or a literal Machine batch includes a scripted sibling
- **THEN** preparation rejects the entire batch before any host dispatch, even with existing grants
- **AND** an ineligible batch requests no script grant in either cell order and cannot execute inactive code or On Load

#### Scenario: Rejected or retired preparation

- **WHEN** an enabled Machine fails preparation or the powered input run ends
- **THEN** no partial or stale batch reaches the engine and failed preparation cannot arm Repeat

### Requirement: Repair media stored in Blue Live cells

The document SHALL include Blue Live in exact-path media discovery and reversible replacement. A replacement MUST preserve unrelated content and cell identity.

#### Scenario: Shared and disabled sources

- **WHEN** an authorized replacement matches a Score path and a nested Live path, with another replacement in a disabled cell
- **THEN** discovery lists each path once and a single history edit repairs every matching occurrence
- **AND** undo restores the original paths and savepoint, redo restores the replacements and reopening preserves the Live data

#### Scenario: Invalid combined repair

- **WHEN** one replacement in a Live repair batch fails validation
- **THEN** all owners, revision and redo remain unchanged

### Requirement: Position-aware internal Mixer moves

A document MUST allow one identity-preserving move of an effect or Send to a validated insertion slot on a compatible Mixer strip. It MUST preserve control and automation identities and restore the original placement on Undo.

#### Scenario: Place an entry between other entries

- **WHEN** the caller moves an entry to a pre-removal slot on another strip or tap
- **THEN** one reversible edit places that exact entry at the slot, including zero in an empty chain or the end of a populated chain
- **AND** Undo and Redo restore each order, key and binding without changing unrelated entries

#### Scenario: Reorder within a chain

- **WHEN** the caller moves forward within one chain
- **THEN** the destination is adjusted once for removal and either slot adjoining the original entry leaves revision and history unchanged

#### Scenario: Reject an unsafe move

- **WHEN** the command has a foreign or stale target, an invalid slot, unsafe Send routing or an unsafe change of opcode binding
- **THEN** XML, identities, revision and history remain unchanged

#### Scenario: Keep playback and ordinary generation bindings safe

- **WHEN** an effect or Send move would change the target of an authored call to a local opcode or a numbered effect wrapper, or leave a writer on or after its destination bus
- **THEN** the move is refused before publication
- **AND** the binding comparison includes both ordinary rendering and playback with eligible bypassed effects behind closed gates

### Requirement: Classify topology edits across history

History SHALL retain enough information to tell a Subchannel or Send edit from an unrelated structural edit across commit, Undo and Redo.

#### Scenario: Preserve the need to replay unrelated edits

- **WHEN** a route-only edit is eligible for a running companion but a separate structural change also requires playback compilation
- **THEN** the latter change cannot be reported as live solely because a route was accepted
- **AND** a fixed companion retains its existing delivery policy

### Requirement: Atomic linked Mixer changes across owner edits

A linked Mixer edit and its owning Arrangement or Score mutation SHALL succeed or fail together on submit, Undo and Redo.

#### Scenario: Reject a later step

- **WHEN** a valid first channel change is followed by an invalid step on application or replay
- **THEN** the project, active keys, references, history position, revision, dirty state and selection remain unchanged and a valid pending redo can still run

#### Scenario: Restore different original names

- **WHEN** a linked channel list and Track group with distinct names are renamed together and the edit is undone
- **THEN** both original names are restored and a missing owner prevents either write

### Requirement: Ordered project Mixer entry paste

Native Rust, WASM and the JavaScript wrapper SHALL accept one nonempty ordered list of project-scoped effect and Send transfers for one channel and tap. An accepted group SHALL create one reversible Mixer edit, one revision advance and one structural edit classification.

#### Scenario: Insert interleaved copies

- **WHEN** an editor pastes an effect, a Send and another copy of the effect after an entry in Pre or Post
- **THEN** the copies appear contiguously in that order before the old successor, with fresh entry, widget, parameter and private opcode identities as applicable. Omitting the anchor or supplying null appends the group

#### Scenario: Preserve authoring and ownership

- **WHEN** a valid group includes bypassed effects, authored curves and a Send whose destination was renamed
- **THEN** the copies preserve enabled states, effect content and curves. The Send follows the destination key and retains its curve with automation disabled and the stored amount as its manual value. Source assignments and permissions remain unchanged

#### Scenario: Reject the entire group

- **WHEN** the group is empty, an anchor is stale or on another tap, or any member is malformed, foreign, unauthorized, unsafe to bind or route, or cannot be allocated
- **THEN** the operation fails without changing XML, identities, allocation position, revision, savepoint, undo or redo authority. No partial edit is published

#### Scenario: Preserve existing writers and opcode calls

- **WHEN** the new order would move a writer behind its destination, redirect an existing effect wrapper call, or break private opcode precedence
- **THEN** the entire paste is rejected before allocating entry or private opcode identities, including when a Send alone would change Subchannel order

#### Scenario: Reverse and restore a complete group

- **WHEN** the editor undoes and redoes a grouped paste across a savepoint
- **THEN** Undo removes just those copies in one action. Redo restores the exact entries, order, keys, bindings and curves together. Revisions keep advancing, dirty state follows the revisited savepoint and a new committed branch invalidates the old redo

### Requirement: Consecutive Mixer placement proof

The portable model SHALL distinguish explicit dependent placement gestures from an equivalent final Mixer image using runtime entry identities, revision and history state. It SHALL expose a detached move projection only for the proven sequence.

#### Scenario: Remove the exact waiting anchor

- **WHEN** one project effect is pasted, an effect moves from another strip immediately before it, a nonempty group of effects is pasted immediately before the mover and the first effect is explicitly removed in consecutive observed edits
- **THEN** the model can provide the move at its original revision without the removed effect or the later group, retaining surviving identities, order and bindings
- **AND** the projection rejects edits and history replay, while the authored document keeps its revision, history, final group and XML unchanged

#### Scenario: Reject ambiguous placement history

- **WHEN** an observation is missing, replayed, folded with another edit, on another history branch or document, or names a different successor or removal target
- **THEN** no move projection is released and the rejected sequence cannot be resumed with a later matching snapshot

### Requirement: Corrected Mixer placement projections

The portable model SHALL prove the placement order of a corrected effect and a dependent move before a grouped paste, retaining runtime identities and the original placement revisions without granting project edit or playback authority.

#### Scenario: Correct an unavailable middle paste in place

- **WHEN** a middle effect paste, cross-strip move immediately before that effect, nonempty grouped effect paste immediately before the mover and single Definition changing the first effect's code occur in consecutive observed publications
- **THEN** the first read-only projection shows the correction at the original paste revision with the mover at its original site
- **AND** the second shows the same corrected effect immediately after the mover at the move revision, with the group present only in the final authored document
- **AND** both retain the original surviving keys, bindings and order without changing authored XML, revision or history

#### Scenario: Reject unproven correction

- **WHEN** the correction changes only metadata, targets another entry, includes additional edits, crosses a publication gap or branch, or comes from replay
- **THEN** no correction projections are released, even for otherwise equivalent final placements

### Requirement: Independent Mixer paste projections

The portable model SHALL distinguish one disjoint single effect paste after the waiting group from a dependent or ambiguous edit, retaining the new runtime key in each projection without modifying authored state.

#### Scenario: Independent paste after a blocked group

- **WHEN** an observed middle effect paste, cross-strip move before it and grouped effect paste before the mover are immediately followed by a single effect paste on another chain distinct from both the source and destination
- **THEN** the detached first view contains only the independent change relative to the base, with its exact inserted key and both original chains restored
- **AND** removal of the middle effect yields the move before the full document, while an explicit code correction yields the corrected paste then the move before the full document
- **AND** these views use only observed earlier delivery slots in order and preserve the independent effect, authored identities, history and actual revision

#### Scenario: Reject ambiguous independent observations

- **WHEN** the new entry overlaps either chain, repeats the independent paste, crosses a branch or revision gap, or comes from replay
- **THEN** the proof cannot authorize the independent view or release its continuation

### Requirement: Paste a project effect before a Mixer entry

The portable Mixer SHALL support an independent effect copy immediately before a required destination entry in the specified channel and tap in one reversible edit. It SHALL reject invalid destinations and retain existing after-anchor and append semantics.

#### Scenario: Insert before the first entry

- **WHEN** a valid transfer targets the first entry by identity
- **THEN** the copy precedes that entry with fresh identities and Undo and Redo restore the original and copied order respectively

#### Scenario: Invalid before-anchor

- **WHEN** a before-anchor is absent, missing or belongs to another chain
- **THEN** the request fails without changing project data, identities, revision or history

#### Scenario: Address the same interior boundary from either side

- **WHEN** a copy is placed before an interior entry or after its immediate predecessor
- **THEN** the same ordered dependency proof is available for a qualifying subsequent move, group and removal
- **AND** before-first placement cannot initiate a middle-insertion proof

#### Scenario: Paste before a row on a disjoint chain during an ordered dependency

- **WHEN** an eligible single effect copy targets the first or an interior entry on a disjoint chain after the blocked group
- **THEN** the independent projection includes the copy at the requested index with its authored identity
- **AND** correction or removal of the blocker preserves that copy and its neighbors

### Requirement: Project a removal that supersedes a pending Mixer move

The portable model SHALL isolate a removal of the first waiting processor from the subsequent pending move and locally unavailable insertion.

#### Scenario: Cut or remove the first mover

- **WHEN** two distinct enabled processors move from Pre in sequence immediately before one locally unavailable effect pasted at the end of a nonempty Post chain on the same strip and the first mover is removed
- **THEN** the isolated view omits the removed processor and the unavailable insertion and keeps the second processor at its original position without mutating the project

#### Scenario: Resolve the unavailable append

- **WHEN** the composer removes the original unavailable processor or explicitly corrects its definition code in a single edit on the same branch
- **THEN** removal needs only the final image while correction places the corrected processor before applying the remaining move
- **AND** no intermediate image reinstates the removed processor

#### Scenario: The sequence is interrupted

- **WHEN** a different target, revision gap or replay interrupts the placement sequence
- **THEN** the unconfirmed sequence cannot authorize further dependent changes
