## ADDED Requirements

### Requirement: Refresh literal Machine clips on repeat

The launcher SHALL retain the active instance and switch confirmed edits at the next eligible wrap.

#### Scenario: Edit while playing

- **WHEN** a loop and a one-shot have started when text changes
- **THEN** the loop adopts the confirmed revision at wrap and the one-shot finishes its original notes

#### Scenario: Failed refresh

- **WHEN** an edit cannot produce a valid revision
- **THEN** the last valid loop continues with a named notice until corrected or stopped
