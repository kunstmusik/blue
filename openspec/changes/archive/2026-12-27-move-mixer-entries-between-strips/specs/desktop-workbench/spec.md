## ADDED Requirements

### Requirement: Reject partial live effect transfers

A session MUST preserve the acknowledged Master Post rack when a still-existing effect has moved to a chain the session cannot adopt. Blue SHALL report the deferred rack and continue to handle independently admissible controls.

#### Scenario: A refused removal precedes a move

- **WHEN** a requested removal never sounds and the same effect moves to another strip after Undo
- **THEN** a later routing update cannot remove just the original sounding processor
- **AND** sibling rack bypass changes wait for a compatible rack or a new Play
