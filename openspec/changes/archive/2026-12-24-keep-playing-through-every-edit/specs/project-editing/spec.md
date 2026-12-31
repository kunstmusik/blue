## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. An edit MUST NOT stop playback, whether the user or an MCP client makes it. The running pass takes what a verified live reconciliation contract admits. Everything else waits for the next Play. Failed regeneration MUST disable fresh playback until recovery.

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

- **WHEN** a control edit, undo or redo changes a value that is compiled into the running pass
- **THEN** playback continues unchanged, the edit is saved in history and a notice says that it is heard on the next Play

#### Scenario: MCP edit the pass cannot take

- **WHEN** an MCP client commits an edit that the running pass cannot take
- **THEN** playback continues unchanged, the edit is saved in history and the result says that it is heard on the next Play

#### Scenario: Edit the score or an instrument during playback

- **WHEN** any other edit, undo or redo commits while a pass plays
- **THEN** playback continues, the edit is saved in history, a notice says that it is heard on the next Play if it changes the sound, and the controls of the pass stay live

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
