## ADDED Requirements

### Requirement: Stable target for a scheduled Track body

The compiler SHALL identify one eligible Track voice by document, Track and replacement identity and allow only its body to change.

#### Scenario: Reused instrument number

- **WHEN** a replacement has the same name and target number
- **THEN** the prior plan rejects the new owner even after a positional reorder
