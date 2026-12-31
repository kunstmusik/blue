## ADDED Requirements

### Requirement: Reconcile qualified return removal during Play

The desktop SHALL distinguish a pending live fallback from retaining the last acknowledged graph, even when two projected graphs look alike.

#### Scenario: Edit and reverse a running removal

- **WHEN** a compatible return is removed during playback
- **THEN** the desktop attempts live adoption without requiring replay and keeps the document edit undoable
- **AND** Undo and Redo use the current owner and revision

#### Scenario: Preserve a refused path

- **WHEN** the last confirmed audio does not permit the requested opening
- **THEN** feedback distinguishes deferred or refused delivery and the previous routing stays in use
- **AND** a later unrelated gesture does not bypass the refusal
