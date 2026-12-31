## ADDED Requirements

### Requirement: Configure MIDI import streams

Blue SHALL show stream settings for a selected MIDI file and open an independent unsaved project after validation and confirmation.

#### Scenario: Cancel

- **WHEN** the user cancels the dialog
- **THEN** no new project opens and no current project changes

#### Scenario: Confirm

- **WHEN** valid settings are confirmed
- **THEN** the new project contains the selected layered notes and tempo, ready for ordinary editing and undo
