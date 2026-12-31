## ADDED Requirements

### Requirement: Reversible BSB slider-bank counts

Blue SHALL support typed, reversible count edits for both slider-bank orientations in the Interface designer.

#### Scenario: Scoped operation and verification

- **WHEN** a bank count changes without losing an authored preset, assigned automation or a referenced replacement
- **THEN** the new size appears under the existing layout rules, surviving members keep their identities, and undo and redo restore the complete state
