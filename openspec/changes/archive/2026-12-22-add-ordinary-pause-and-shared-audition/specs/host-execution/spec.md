## ADDED Requirements

### Requirement: Ordinary RuntimeScore pause and resume

`EngineSession` SHALL support `Pause` and `Resume` across `Stock`, `Scheduled`, and `TrackMedia` shared RuntimeScore sessions while preserving `run_token`, paused beat/frame reporting, and clean `Stop` from either state.

#### Scenario: Pause and resume Scheduled playback

- **WHEN** `pause_scheduled` and then `resume_scheduled` run on an active `Scheduled` session
- **THEN** the engine reports `Paused` and then `Playing`, `stop_scheduled` succeeds from either state, and `publish_scheduled` is rejected while paused

#### Scenario: TrackMedia accounts for paused frames

- **WHEN** a `TrackMedia` session pauses at frame `P` and resumes at frame `R`
- **THEN** `terminal_frame` shifts forward by `R - P`, paused state reports the frozen beat and frame, and `stop_track_media` succeeds from `Paused`

### Requirement: Shared in-engine audition transactions

When the engine advertises `runtime-score-shared-audition-v1`, `EngineSession` SHALL encode and execute `SHARED_TRANSACTION_STAGE`, `DECIDE`, and `READ` (v1) on an active `clips::Session` without breaking `clips_state()` invariants or shutting down the session.

#### Scenario: Audition owns transport then completes or stops

- **WHEN** `start_shared_audition` adopts a compatible score on an active `clips::Session`
- **THEN** `clips_state()` reports `audition_active = true` using `SHARED_TRANSACTION_READ` until `stop_shared_audition` or natural completion returns the session to `Parked` or `Project` mode and synchronizes `run_token`

#### Scenario: Staged or adopted audition is rejected

- **WHEN** the engine rejects, cancels, or reports stale for an audition stage or adopt request
- **THEN** any pending candidate is cancelled cleanly, a typed error is returned, and the owning `clips::Session` remains usable

#### Scenario: Missing capability reports false

- **WHEN** the peer omits `runtime-score-shared-audition-v1`
- **THEN** `supports_shared_audition` returns `false` and `start_shared_audition` returns `UnsupportedCapability`
