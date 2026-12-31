## ADDED Requirements

### Requirement: Single audible boundary for terminal return removal

During eligible live return removal the managed Score SHALL preserve the pass and change incoming contributions at one native boundary.

#### Scenario: Direct output and parallel Send

- **WHEN** a held source sends both direct and parallel signals into the same eligible return and that return is removed
- **THEN** both contributions reach Master at one receipt with one 10 ms output correction
- **AND** Undo and Redo change both paths together with no retrigger or duplicate signal
