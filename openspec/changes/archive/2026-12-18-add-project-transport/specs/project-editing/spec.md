## ADDED Requirements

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
- **AND** each committed change or history traversal cancels any active playback or generation
