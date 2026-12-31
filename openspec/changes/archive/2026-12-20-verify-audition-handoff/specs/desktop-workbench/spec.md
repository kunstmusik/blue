## ADDED Requirements

### Requirement: Selection audition playback ownership

Blue SHALL maintain one playback owner when starting or interrupting a selection audition with another project audio request.

#### Scenario: Competing playback

- **WHEN** another playback mode owns the project
- **THEN** a handoff must preserve a single performer and retire obsolete responses

#### Scenario: Interrupted audition

- **WHEN** the user stops during preparation or performance
- **THEN** no late preparation may restart playback or retain active voices
