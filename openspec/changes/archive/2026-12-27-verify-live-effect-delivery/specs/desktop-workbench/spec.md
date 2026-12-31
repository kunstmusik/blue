## ADDED Requirements

### Requirement: Audible Master Post library and writer delivery

For a qualified stereo Score the desktop SHALL keep the same performance while adopting an eligible delay from the Effects Library or handing an installed gain to automation and back. Verification MUST distinguish audible results from project changes and engine acknowledgements.

#### Scenario: Transfer a delay into an empty chain during Play

- **WHEN** the composer drags a supported delay from the user library into Master Post, undoes it and redoes it while the Score sounds
- **THEN** the same pass records separate adoptions, both channels contain the first echo after each insertion and the dry signal returns on removal
- **AND** Redo restores the project identity while a separate transfer after Undo gets a fresh identity

#### Scenario: A bound gain changes writers

- **WHEN** the composer previews an installed manual gain, assigns automation, changes its value and returns to manual control using history
- **THEN** both channels follow the current writer on the same pass
- **AND** the former preview cannot retake control and a new manual edit and Undo are audible
