## ADDED Requirements

### Requirement: Playback and project commands across desktop frames

Blue SHALL route playback, loop and project close commands through the owning project and scope marker shortcuts to Score focus.

#### Scenario: Transport

- **WHEN** F9 reaches a project with active playback
- **THEN** the command follows the transport state without starting a competing run

#### Scenario: Project close

- **WHEN** the project shortcut is pressed from a floating frame
- **THEN** the owning project handles dirty changes and cancellation

#### Scenario: Editing

- **WHEN** brackets are typed outside focused Score
- **THEN** the Score markers stay unchanged
