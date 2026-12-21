## ADDED Requirements

### Requirement: Remember MIDI import grouping

Blue SHALL remember MIDI import grouping.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer sets and applies the MIDI import default, reopen the settings and preselect it on a new import. A per-import override SHALL remain local to that dialog.
