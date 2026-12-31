## ADDED Requirements

### Requirement: Selected Track playback and scheduled media

The desktop SHALL display and audition the selected AudioClip independently and preserve eligible source offsets in managed playback.

#### Scenario: Selected preview

- **WHEN** the user previews one linked Track clip
- **THEN** the isolated playback uses its authored region and excludes other Score placements while retaining project-wide compilation context without changing history

#### Scenario: Scheduled excerpt

- **WHEN** a supported original-speed excerpt is played through prepared media
- **THEN** the engine starts at the correct source offset and respects the range, or declines preparation before publication
