## ADDED Requirements

### Requirement: Continue editing a saved Send in shared playback

The desktop SHALL recognize a qualified saved manual path after opening a project, keep the earlier routes audible during eligible parallel edits and refuse stale or unsupported graph substitution.

#### Scenario: Edit a reopened mix

- **WHEN** a held source uses a saved Send and the user adds, adjusts or undoes a parallel path
- **THEN** the captured audio follows the stored and changed paths independently without restarting the source

#### Scenario: Delayed startup

- **WHEN** the graph changes before confirmation
- **THEN** an unconfirmed topology remains deferred until a compatible restoration or a fresh playback session
