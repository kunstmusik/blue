## ADDED Requirements

### Requirement: Managed post-fader send controls

Blue SHALL allow a supported existing post-fader send to adopt level and enablement changes in one managed performance.

#### Scenario: Changed send

- **WHEN** a supported send amount or enablement changes
- **THEN** the correct destination receives the revised contribution

#### Scenario: Unknown owner

- **WHEN** a send no longer has the expected identity
- **THEN** the engine cannot adopt a revision for a different entry
