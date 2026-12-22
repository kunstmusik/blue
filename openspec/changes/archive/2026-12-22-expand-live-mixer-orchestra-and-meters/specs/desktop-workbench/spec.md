## ADDED Requirements

### Requirement: Meters on shared playback

The workbench SHALL show run-scoped mixer meters on shared Stock, Scheduled, TrackMedia, Clips and powered Project Audio playback whenever metering is requested, without falling back to the ordinary writer for metering alone.

#### Scenario: Metered Score plays on the shared engine

- **WHEN** the user enables meters and plays a project that is eligible for a shared session
- **THEN** playback uses the shared session, the Mixer panel shows readings for the active pass, and looping playback still uses the ordinary writer

#### Scenario: Stop, Park and replay

- **WHEN** playback stops, parks, completes or the session is torn down
- **THEN** meters clear to Idle, a later Play binds a new pass, and no reading from the retired pass reappears

#### Scenario: Metering coexists with live Orchestra

- **WHEN** a metered shared Scheduled session admits a live Orchestra
- **THEN** the session starts with shared meters rather than the ordinary meter manifest and instrument replacement still qualifies

#### Scenario: Engine publishes no meter frame

- **WHEN** the running engine publishes no meter frame for the session
- **THEN** the panel reports metering unavailable, presents no fabricated samples and playback continues

### Requirement: Routed Send amount preview

On a routed live mixer session, dragging a Send amount SHALL be heard before commit through `MIXER_ROUTING_CONTROL`, while gates and Send toggles remain ordering barriers for routing revisions.

#### Scenario: Preview then commit

- **WHEN** a Send amount is previewed and then committed
- **THEN** preview control writes precede the committed routing revision and the committed graph carries the final amount

#### Scenario: Preview cannot overtake a barrier

- **WHEN** a mute or Send toggle is queued or unconfirmed
- **THEN** no preview control write is delivered until that barrier is confirmed

#### Scenario: Refused preview

- **WHEN** the engine refuses a preview control write
- **THEN** the preview ends with a notice, history is unchanged and the committed mix continues
