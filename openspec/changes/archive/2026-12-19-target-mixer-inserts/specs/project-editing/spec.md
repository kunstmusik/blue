## ADDED Requirements

### Requirement: Stable mixer inserts

The document SHALL address mixer entries by document-local identity and publish validated changes through revision-bound history.

#### Scenario: Reorder effects that share a name

- **WHEN** one insert moves between pre and post chains
- **THEN** its identity and bindings follow it and undo restores its original position without changing its neighbor

#### Scenario: Reject unsafe changes

- **WHEN** a command targets an obsolete entry or revision, an invalid destination or deletion of a referenced parameter
- **THEN** the document, history and live targets remain unchanged
