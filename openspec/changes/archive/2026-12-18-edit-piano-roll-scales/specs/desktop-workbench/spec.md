## ADDED Requirements

### Requirement: Choose a scale in piano roll properties

The desktop SHALL offer a Scala file chooser beside the scale name and restore 12TET by right-clicking the name.

#### Scenario: Complete or abandon the picker

- **WHEN** the composer chooses a readable valid .scl file for the current placed roll
- **THEN** one history entry updates the scale name, base frequency, pitch grid and generated score
- **AND** cancellation, read errors, bad text and late replies cannot replace the tuning or target another roll
- **AND** the chooser releases Save before file I/O and notes with no row anywhere in the grid stay in the project outside the selection

#### Scenario: Reset while a draft exists

- **WHEN** the composer right-clicks the scale field
- **THEN** valid pending text is settled before reset and an invalid draft prevents the reset
