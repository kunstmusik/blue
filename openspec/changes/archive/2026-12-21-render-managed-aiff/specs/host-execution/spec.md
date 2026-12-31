## ADDED Requirements

### Requirement: Managed AIFF disk rendering

Blue SHALL provide a managed PCM16 AIFF export in addition to WAV for Render to Disk.

#### Scenario: Scoped operation and verification

- **WHEN** a user selects a supported AIFF destination in Render to Disk
- **THEN** the staged audio validates as a complete AIFF recording before no-clobber publication and cancellation leaves no destination
