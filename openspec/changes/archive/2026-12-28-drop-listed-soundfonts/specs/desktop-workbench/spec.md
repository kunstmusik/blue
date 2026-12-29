## ADDED Requirements

### Requirement: Inspect listed SoundFonts by drag

Blue SHALL inspect listed SoundFonts by drag.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer drops a listed SF2 on SoundFont Viewer, resolve the same listed file and show its metadata without editing the project. The newest open SHALL win and a vanished entry SHALL produce a diagnostic.
