## ADDED Requirements

### Requirement: Tap identity for a routed Pre Send

The live routing plan SHALL preserve source, tap, stable entry, order and destination independently of display names and chain indices.

#### Scenario: Pre and Post together

- **WHEN** both chains have an entry at index zero
- **THEN** the plan assigns distinct owners and samples the Pre signal before the fader
