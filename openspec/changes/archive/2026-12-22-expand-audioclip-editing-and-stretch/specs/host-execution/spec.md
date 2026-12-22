## ADDED Requirements

### Requirement: Multi-Track prepared scheduled media

Blue SHALL prepare scheduled media across multiple audio-only Tracks with independent dry mixer routing, per-Track mono classification, monotonic event ordering, and safe rejection of mixed or unsupported mixer configurations.

#### Scenario: Multiple audio-only Tracks with mixed mono and stereo routes

- **WHEN** a project contains multiple audio-only Tracks with enabled dry mixer channels and overlapping clips (including empty auxiliary Tracks)
- **THEN** `prepare_track_score` emits distinct `track_key`s, monotonic `source_order`, sorted `start_beat`, per-Track reader targets routed to each Track's mixer bus, and per-Track `mono_tracks` classification
- **AND** `matches_track_source` verifies every Track's resolved source identity

#### Scenario: Constant-tempo synced excerpt in a multi-tempo project

- **WHEN** a Sync or Repitch AudioClip lies entirely inside a constant-tempo segment of a multi-tempo project
- **THEN** ordinary CSD generation compiles the stretched voice cleanly while clips crossing a tempo step or ramp continue to be rejected
