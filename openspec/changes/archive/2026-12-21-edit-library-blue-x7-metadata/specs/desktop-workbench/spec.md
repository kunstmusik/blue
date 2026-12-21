## ADDED Requirements

### Requirement: Detached BlueX7 library metadata

Blue SHALL expose a detached BlueX7 library voice name and comments while preserving its instrument payload.

#### Scenario: Scoped operation and verification

- **WHEN** a composer edits metadata on a BlueX7 copy in the library
- **THEN** saving and reloading retain all voice settings outside the changed fields, and switching to a separate same-name item keeps drafts independent
