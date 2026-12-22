## ADDED Requirements

### Requirement: Shared Score control ownership

`EngineSession` SHALL accept the compiled control and gate catalog of a shared Scheduled or Track audio Score and confirm each write with the rules of ordinary playback.

#### Scenario: Writable catalog

- **WHEN** a shared Score starts with a plan that matches its startup
- **THEN** only that plan's unlocked manual channels and its gate signature are accepted

#### Scenario: Mismatched catalog

- **WHEN** the plan's channels, document, revision or gate signature differ from the shared startup
- **THEN** the session refuses to start before launching an engine

#### Scenario: Paused Score

- **WHEN** a control or gate is written while the shared Score is paused
- **THEN** the write is confirmed without resuming the Score

### Requirement: Send recovery on the real engine

The refused Send recovery SHALL be verified with refusals produced by Blue Engine and measured from its audio output.

#### Scenario: Full control queue

- **WHEN** Blue Engine refuses a previewed Send because its control queue is full
- **THEN** the captured return level comes back to the committed amount after the queue drains

## MODIFIED Requirements

### Requirement: Advisory shared-session mixer meters

When a shared meter layout is configured, `EngineSession` SHALL subscribe to `engine.meters` and report key-mapped RMS, peak and interval-maximum readings in layout order on each state observation of a shared Stock, Scheduled, TrackMedia, Clips or live-input session.

#### Scenario: Valid frame maps by channel key

- **WHEN** the engine publishes a frame whose entries are in any order and cover every layout key
- **THEN** the next observation reports one lane per layout output in request order with the latest RMS and peak and the greatest peak of all frames since the previous observation

#### Scenario: Defective frame retires readings

- **WHEN** a frame is truncated, carries trailing bytes, declares another output count, repeats or omits a layout key, holds a non-finite value, or does not advance the sequence
- **THEN** readings are retired, the next observation reports meters unavailable, the last valid sequence is unchanged and the session keeps running

#### Scenario: Keys outside the layout are skipped

- **WHEN** a frame carries entries for keys that are not in the layout, such as live-mixer route meters
- **THEN** those entries are ignored and the remaining readings are reported

#### Scenario: Transport transitions retire readings

- **WHEN** a command stops or parks the session or stops all clips, or a session that no longer renders is observed
- **THEN** readings are retired and every frame read until one full publication interval after the acknowledgement is discarded, so a frame still in transit is never reported

#### Scenario: Completion on a powered session

- **WHEN** a Score completes on a session that keeps rendering live input
- **THEN** the observation reports the new run token without readings and the same discard interval applies

#### Scenario: Frame larger than the receive buffer

- **WHEN** a frame exceeds the current receive buffer but not the protocol ceiling
- **THEN** that frame is retired, the buffer grows, later frames are read completely and the session does not fail

#### Scenario: Ordinary meters keep their path

- **WHEN** a pass is configured with the ordinary meter manifest
- **THEN** shared meters are not configured on the same pass and ordinary meter windows behave as before
