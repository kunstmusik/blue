## ADDED Requirements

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

- **WHEN** the session stops, parks, stops all clips, completes or ends
- **THEN** no reading from before the transition is reported by a later observation

#### Scenario: Frame larger than the receive buffer

- **WHEN** a frame exceeds the current receive buffer but not the protocol ceiling
- **THEN** that frame is retired, the buffer grows, later frames are read completely and the session does not fail

#### Scenario: Ordinary meters keep their path

- **WHEN** a pass is configured with the ordinary meter manifest
- **THEN** shared meters are not configured on the same pass and ordinary meter windows behave as before

### Requirement: Mixer routing control writes

On a routed live mixer session, `EngineSession` SHALL encode `MIXER_ROUTING_CONTROL` with a fence pinned to the audible revision and report the native outcome without retrying an ambiguous reply.

#### Scenario: Send amount control write

- **WHEN** a routed Send amount is written with a token from the current routing status
- **THEN** the request carries the token, its incarnation, a nonzero advancing sequence, the Send kind and the value, and a Pending or Applied outcome is reported as accepted

#### Scenario: Refused control write

- **WHEN** the engine answers StaleBase, Unsupported, Capacity or a malformed reply
- **THEN** StaleBase refreshes the routing status and retries exactly once, any other outcome is reported as a typed refusal, and nothing is re-sent on a new engine
