## ADDED Requirements

### Requirement: Classify topology edits across history

History SHALL retain enough information to tell a return or Send edit from an unrelated structural edit across commit, Undo and Redo.

#### Scenario: Preserve the need to replay unrelated edits

- **WHEN** a route-only edit is eligible for a running companion but a separate structural change also requires playback compilation
- **THEN** the latter change cannot be reported as live solely because a route was accepted
- **AND** a fixed companion retains its existing delivery policy
