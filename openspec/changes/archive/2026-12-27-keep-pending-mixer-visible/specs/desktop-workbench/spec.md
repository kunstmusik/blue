## ADDED Requirements

### Requirement: Keep live Mixer edits visible during deferral

The workbench SHALL expose a current pending or partial live Mixer update in Mixer without switching to Output and SHALL preserve access to the detailed log.

#### Scenario: Continue editing a pending chain

- **WHEN** a live Mixer edit is deferred or only part of a chain has been applied
- **THEN** the composer can operate the next row in the same Mixer without reopening the panel
- **AND** the current warning is visible above the strips

#### Scenario: Retire pending status

- **WHEN** the pending change is fully resolved or its playback session ends
- **THEN** the pending notice clears and an older session cannot restore it
- **AND** unrelated engine errors keep their existing presentation
