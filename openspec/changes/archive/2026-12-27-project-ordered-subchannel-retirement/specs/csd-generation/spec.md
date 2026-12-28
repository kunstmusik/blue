## ADDED Requirements

### Requirement: Ordered Score processor reduction on Subchannel removal

The portable model SHALL validate removal and restoration of a qualified saved Subchannel on ordinary Score against the acknowledged ordered image, including bypassed entries and inserts added during this pass.

#### Scenario: Add independent taps without a gain expression

- **WHEN** each output delays its corresponding stereo input by a qualified literal duration without a multiplier
- **THEN** the ordinary ordered Score image represents the same taps as explicit unity gain while retaining the authored project text
- **AND** swapped inputs, malformed products, additional statements and invalid durations remain ineligible

#### Scenario: Remove and restore only the affected owners

- **WHEN** a saved Pre gain is bypassed after adding a live Pre delay and the user removes the Subchannel receiving two manual Post Sends
- **THEN** only its own entries disappear, both Sends retain identity and amount while targeting Master, and every surviving processor keeps its ordered site with Master last
- **AND** Undo restores the same authored identities and destinations, the gain still bypassed ahead of the enabled delay, on a fresh strip incarnation

#### Scenario: Reject an unrelated change in either direction

- **WHEN** an attempted reduction or restoration also changes another owner, substitutes an identical-looking entry, alters order or restores an unexpected bypass state
- **THEN** validation fails without replacing confirmed placement or authorizing a gate-only publication of the rejected change
- **AND** the committed project remains available for save and later playback
