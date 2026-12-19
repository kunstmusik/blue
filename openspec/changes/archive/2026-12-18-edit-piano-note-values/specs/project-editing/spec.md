## ADDED Requirements

### Requirement: Edit values and template of placed piano notes

The document SHALL apply a batch of values to one definition atomically and replace or clear one note's optional template without changing note identity or unrelated values.

#### Scenario: Change the sound of a chord

- **WHEN** one or more valid note values change or a note gets a different template
- **THEN** XML reload and score generation use the edited values and templates
- **AND** undo and redo restore the exact original and edited state including keys and authored field order

#### Scenario: Reject invalid or obsolete data

- **WHEN** values are out of range, fractional for a discrete field, duplicated, detached or stale
- **THEN** no partial change or playback invalidation occurs
