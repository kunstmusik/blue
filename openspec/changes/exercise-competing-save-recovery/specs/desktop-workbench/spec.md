## ADDED Requirements

### Requirement: Competing saves and draft recovery

Blue SHALL protect recoverable edits and competing disk changes.

#### Scenario: Conflict

- **WHEN** the disk differs at final comparison
- **THEN** the competing bytes survive and local edits remain recoverable

#### Scenario: Quit veto

- **WHEN** a pending save fails or is cancelled
- **THEN** the affected project stays open with its draft or committed unsaved edit
