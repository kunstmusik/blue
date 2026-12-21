## ADDED Requirements

### Requirement: SoundObject selection geometry and measurement

Blue SHALL support shift, reverse, alignment, Follow the Leader and grouping on compatible SoundObject selections, and set subjective duration from validated objective measurements.

#### Scenario: Mixed selection

- **WHEN** several compatible placements move together
- **THEN** their content and stable keys survive the move and its inverse

#### Scenario: Measurement failure

- **WHEN** any selected object cannot yield a finite positive duration without a missing dependency
- **THEN** the whole measurement fails without publishing an edit

#### Scenario: Unchanged measurement

- **WHEN** all durations already match
- **THEN** history and redo remain intact
