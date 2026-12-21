## ADDED Requirements

### Requirement: Engine availability diagnostics

Blue SHALL report the configured Blue Engine and Csound availability from an explicit check without starting audio.

#### Scenario: Missing installation

- **WHEN** the selected executable or library cannot be used
- **THEN** the user sees a diagnostic identifying the missing prerequisite

#### Scenario: Successful check

- **WHEN** the configured installation reports compatible capabilities
- **THEN** settings display the outcome without opening an audio stream
