## ADDED Requirements

### Requirement: Channel strip groups and gates

The Mixer SHALL keep Master fixed, group tracks by list in project order and expose linked group rename, extra render time, mute and eligible solo controls in the active frame.

#### Scenario: Repeated titles

- **WHEN** two nonempty track lists share a title and contain unnamed tracks
- **THEN** the groups remain distinct, numbering restarts per list and rename addresses only a uniquely associated list

#### Scenario: Explain effective mute

- **WHEN** solo excludes a dry output while a send remains audible
- **THEN** the strip distinguishes that state from authored mute and total exclusion. Master has no solo button

#### Scenario: Competing edits

- **WHEN** a numeric or group draft is cancelled, invalid, or loses its original project, revision or presentation
- **THEN** no partial edit is accepted and an unrelated pending edit remains recoverable
