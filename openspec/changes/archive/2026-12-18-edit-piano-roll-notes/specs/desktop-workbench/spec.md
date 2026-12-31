## ADDED Requirements

### Requirement: Enter and remove notes in a placed piano roll

The desktop SHALL use Shift and the primary button in empty visible grid space to preview a note and append it once on valid release. Delete and Backspace SHALL act on the focused roll's selected note without deleting the score placement.

#### Scenario: Draw on the local beat grid

- **WHEN** the user Shift-presses on 8.00 at local beat 5.28 with beat snap, drags one beat right and releases
- **THEN** a gray note previews first at beat 5 for one beat, then for two beats, remaining on 8.00 regardless of vertical motion
- **AND** only release changes the document, with one history step, preserving the prior selection
- **AND** a Shift-click on a note cannot create a duplicate

#### Scenario: Enter without snap and cancel

- **WHEN** the roll has snap disabled
- **THEN** the press uses its unsnapped position and the initial and minimum duration equal five unzoomed pixels
- **AND** Escape, lost ownership, another command, an invalid release or a change of target or geometry discards the candidate and any stale submission without consuming redo

#### Scenario: Remove only the intended note

- **WHEN** Delete or Backspace acts in the focused editable roll
- **THEN** it removes the selected note in one undoable operation and clears its selection
- **AND** a surviving selection follows its identity through changes of sibling indices, undo and redo
- **AND** empty selection, read-only mode, pending drafts or stale input cannot remove notes or the parent placement
