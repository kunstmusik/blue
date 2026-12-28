## ADDED Requirements

### Requirement: Exercise sustained Mixer editing and recovery

A qualified Mixer performance SHALL retain the intended signal and source ownership through repeated edits and reversals and SHALL clean up after cancellation or failure.

#### Scenario: Repeated edits

- **WHEN** a supported route is changed and reversed repeatedly
- **THEN** the captured signal follows the confirmed edits and a reopened final project renders the intended result

#### Scenario: Recovery

- **WHEN** an edit fails or is cancelled before shutdown
- **THEN** the last safe state remains recoverable and a fresh run cannot inherit stale work
