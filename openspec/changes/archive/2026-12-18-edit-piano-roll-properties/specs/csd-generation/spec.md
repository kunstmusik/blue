## ADDED Requirements

### Requirement: Render named piano roll instruments

For generated PianoRoll events the compiler SHALL support a quoted instrument name as the first score field. This exception SHALL leave the numeric and Machine syntax of other score sources unchanged. Template expansion SHALL respect the score event byte limit before allocating an expanded string.

#### Scenario: Use a named instrument

- **WHEN** a roll's template expands `<INSTR_ID>` for an authored name such as `Soft Chord`
- **THEN** the generated event preserves that name as a single quoted instrument and retains the other p-fields

#### Scenario: Reject ambiguous instrument substitutions

- **WHEN** a name inserted into a quoted instrument through `<INSTR_NAME>` would alter the field boundaries or inject another event
- **THEN** compilation returns a diagnostic without emitting a partial score or changing the project
