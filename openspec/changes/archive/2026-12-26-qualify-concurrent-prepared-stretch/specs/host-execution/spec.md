## ADDED Requirements

### Requirement: Concurrent prepared stretch on independent Tracks

The host SHALL isolate simultaneous prepared readers by Track, placement and run, sharing only verified identical derivatives. A tempo variation inside a stretched pass SHALL remain unsupported.

#### Scenario: Overlapping readers

- **WHEN** two Tracks use overlapping excerpts with different stretch recipes
- **THEN** each contributes its own expected signal and their combined stereo output agrees with offline rendering

#### Scenario: Changed source

- **WHEN** a source is replaced during preparation or a run is cancelled
- **THEN** stale derivatives cannot enter a new run and unused resources are reclaimed

#### Scenario: Ramp crossing

- **WHEN** a stretched pass crosses a ramp or a small tempo step
- **THEN** preparation reports the limitation before adoption and never approximates the pass at its initial tempo

## MODIFIED Requirements

### Requirement: Multi-Track prepared scheduled media

Blue SHALL prepare scheduled media across multiple audio-only Tracks with independent dry mixer routing, per-Track mono classification, monotonic event ordering, and safe rejection of mixed or unsupported mixer configurations.

#### Scenario: Multiple audio-only Tracks with mixed mono and stereo routes

- **WHEN** a project contains multiple audio-only Tracks with enabled dry mixer channels and overlapping clips (including empty auxiliary Tracks)
- **THEN** `prepare_track_score` emits distinct `track_key`s, events sorted by `start_beat` with original traversal `source_order` breaking ties, per-Track reader targets routed to each Track's mixer bus, and per-Track `mono_tracks` classification
- **AND** `matches_track_source` verifies every Track's resolved source identity

#### Scenario: Constant-tempo synced excerpt in a multi-tempo project

- **WHEN** a Sync or Repitch AudioClip lies entirely inside a constant-tempo segment of a multi-tempo project
- **THEN** ordinary CSD generation compiles the stretched voice cleanly while clips crossing a tempo step or ramp continue to be rejected
