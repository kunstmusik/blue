## ADDED Requirements

### Requirement: Capture a grant-bound Mixer sample

The host SHALL require an explicit audio grant to capture one bounded mono WAV at the requested rate and SHALL preserve the authorized bytes separately from the original path.

#### Scenario: Revalidate an authorized capture

- **WHEN** a prepared sample is checked for subsequent use
- **THEN** authorization, cancellation, source identity, reference resolution and contents are checked again
- **AND** a failed check cannot silently substitute another recording

#### Scenario: Correct a failed choice

- **WHEN** a missing or unsupported selection is replaced with an eligible one under an active grant
- **THEN** a new capture can succeed independently without running project code or changing playback
