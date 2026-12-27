## ADDED Requirements

### Requirement: Common voice controls for user library BlueX7 instruments

The Library Item Editor SHALL expose Algorithm, signed Key Transpose in semitones and Feedback for existing user BlueX7 instruments. It SHALL keep automated values unavailable for editing and own each pending voice independently of project history and playback.

#### Scenario: Return to a parked voice

- **WHEN** a composer changes the controls, switches to a same-name item and returns
- **THEN** the pending settings belong only to the original item and stale callbacks cannot change either draft
- **AND** Revert restores that item’s saved values without changing the project

#### Scenario: Publish one revision

- **WHEN** the composer saves Algorithm 5, Key Transpose +12, Feedback 2 and changed comments together
- **THEN** one library revision stores Algorithm 5, transpose 36, Feedback 2 and the comments and reopening displays 12 semitones above the original pitch
- **AND** a sibling, previous Orchestra copies and active playback remain unchanged

#### Scenario: Recover an unsaved edit

- **WHEN** field validation fails or the stored revision conflicts
- **THEN** the draft remains available for correction or reconciliation and the editor does not overwrite the newer item

#### Scenario: Retain keyboard ownership and the scrolled field

- **WHEN** a composer selects Algorithm from a tree preview and immediately uses Cmd/Ctrl+S
- **THEN** the edit goes to the library item and the project stays unchanged
- **AND** correcting and saving a scrolled Feedback field at 300% zoom preserves the visible field and its focus
