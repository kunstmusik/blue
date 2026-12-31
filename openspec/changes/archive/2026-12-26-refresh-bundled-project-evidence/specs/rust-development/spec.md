## ADDED Requirements

### Requirement: Digest-matched project evidence

Blue SHALL reject mismatched project evidence before publishing refreshed coverage.

#### Scenario: Changed bytes

- **WHEN** a known path has new content
- **THEN** prior host results cannot qualify the new digest

#### Scenario: Missing observation

- **WHEN** a runtime stage has no matching evidence
- **THEN** it stays unrun with its next check recorded
