## ADDED Requirements

### Requirement: Trim streamed Original Score excerpts

The TypeScript reference SHALL silence each bounded Original Score stream at its exclusive output end even when the scheduled note continues into control block padding.

#### Scenario: Entry and channel isolation

- **WHEN** playback begins partway through a mono or stereo excerpt
- **THEN** the stream retains its source offset and plays at most the independently rounded end frame minus the independently rounded entry frame, rounding half frames up for both
- **AND** gating one reader leaves other readers on the same output untouched

#### Scenario: Compare both exchanged edits

- **WHEN** the reviewed original and edited Welcome projects render through both generators
- **THEN** both stereo PCM streams match through the last selected sample and all subsequent block padding is silent
