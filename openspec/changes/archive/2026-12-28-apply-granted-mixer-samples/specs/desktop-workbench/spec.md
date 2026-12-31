## ADDED Requirements

### Requirement: Deliver an authorized sample insertion on an ordinary Score

The desktop SHALL prepare the supported Master Pre sample insertion only for the current nonlooping ordinary Score and under that project's explicit audio grant, outside the UI thread.

#### Scenario: Install a recording in a running Score

- **WHEN** an eligible edit requests an authorized mono recording on an empty rack
- **THEN** the same running performance adopts the current recording and retains project history
- **AND** the reader uses private audio independently of later changes to the original

#### Scenario: Refuse unavailable or outdated recordings

- **WHEN** the recording is missing, inaccessible, or superseded before publication
- **THEN** the old mix continues without adopting the stale request
- **AND** a correction can follow an explicit return to the dry rack without implicit folder authorization
