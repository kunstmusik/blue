## ADDED Requirements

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
