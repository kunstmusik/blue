## ADDED Requirements

### Requirement: Repair of stored audio and source ruler units

Blue SHALL repair Frozen and project-library audio through the existing scoped batch and offer a calibrated source-beat waveform ruler.

#### Scenario: Scoped operation and verification

- **WHEN** a user relinks stored audio in a saved project or selects Beats on the waveform of a calibrated clip
- **THEN** the repair preserves object identities, timing and canonical reopen and the ruler changes display units without modifying the project

#### Scenario: Trim a bounded source excerpt

- **WHEN** a user drags an In or Out edge of an explicitly bounded Track clip waveform
- **THEN** release while the project and editor scope remain current commits one undoable source range rounded to the source sample grid
- **AND** cancellation leaves the original source range and project history intact
