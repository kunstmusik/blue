## ADDED Requirements

### Requirement: Replace a placed piano roll tuning

The document SHALL accept Scala text and reset to 12TET through typed reversible operations. The complete tuning SHALL survive XML reload and determine generated pitches without rewriting note coordinates.

#### Scenario: Load a different period

- **WHEN** the composer imports a smaller scale with a non-octave period
- **THEN** degree zero is unison and the last declared interval is the period
- **AND** the original note keys, pitches as authored, overrides, fields and other rolls remain intact through undo and redo

#### Scenario: Reject malformed input or ignore unchanged tuning

- **WHEN** an import is invalid, too large, stale or equivalent to the current scale
- **THEN** it does not advance history, interrupt playback or discard redo
