## ADDED Requirements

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
