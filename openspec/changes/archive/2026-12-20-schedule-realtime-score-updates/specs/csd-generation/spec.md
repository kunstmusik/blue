## ADDED Requirements

### Requirement: Prepare a bounded shared Score revision

For a supported scheduled Score the portable compiler SHALL expose attributable events, enabled targets, effective timing, startup dependencies and the release window as one consistent revision. Unsupported or ambiguous material MUST produce an eligibility reason without losing music.

#### Scenario: Move a future note

- **WHEN** a user moves one future note of a directly placed PianoRoll using an unchanged numeric instrument
- **THEN** the candidate keeps the identities of the moved note and unaffected voices, preserves deterministic simultaneous-event order and matches the reference transport window, tempo and event content

#### Scenario: Distinguish unsupported inputs

- **WHEN** a required field exceeds the admitted limits, a source cannot be mapped uniquely or the project requires an unqualified Track, mixer, parameter or startup change
- **THEN** the result names the unsupported condition without publishing a truncated schedule or losing the original document
