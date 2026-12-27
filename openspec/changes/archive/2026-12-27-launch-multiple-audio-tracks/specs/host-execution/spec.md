## ADDED Requirements

### Requirement: Atomic audio scene publication

The host SHALL publish a complete verified reader set under one project audio grant and managed session, with independent bindings and negotiated capacity checks.

#### Scenario: Partial recording set

- **WHEN** one source is missing, outside the grant or replaced before admission, or the engine lacks enough reader slots
- **THEN** the scene cannot start with only the remaining readers

#### Scenario: Stale source during playback

- **WHEN** a recording changes after scene launch
- **THEN** a new launch using the stale capture fails, existing readers retain their captured bytes and Stop remains available

#### Scenario: Replacement during another source check

- **WHEN** an already checked recording is replaced while another recording is being compared
- **THEN** the final collective path and metadata check rejects the stale set before publication

#### Scenario: Fewer voice records than the two looping recordings require

- **WHEN** two full-length looping recordings each retain a prior voice across the next onset and only three voices are available
- **THEN** the host refuses publication even when the engine allows two simultaneous starts

#### Scenario: Partial cancellation before Ready

- **WHEN** a pending launch and Stop lose a member and the audio grant is withdrawn
- **THEN** Ready may still complete a surviving Stop but cannot start a surviving recording
