## ADDED Requirements

### Requirement: Mixer meters for each playback writer

The workbench SHALL show run-scoped mixer meters whenever metering is requested. Powered Project Audio SHALL read them from its shared session. Score playback that needs the ordinary writer for its enabled mixer SHALL keep the ordinary meter windows.

#### Scenario: Metered Score uses the writer that owns its mixer

- **WHEN** the user enables meters and plays a Score whose mixer gates require the ordinary writer
- **THEN** playback uses the ordinary writer with its own meter layout and the Mixer panel shows readings for the active pass

#### Scenario: Metered powered Project Audio

- **WHEN** Project Audio is powered with meters enabled
- **THEN** the shared session supplies the readings without the ordinary meter manifest

#### Scenario: Project Audio edit keeps meters

- **WHEN** a Blue Live or MIDI Input edit advances the document of a running powered session without changing its mixer
- **THEN** the Mixer panel keeps showing that session's readings

#### Scenario: Stop, Park and replay

- **WHEN** a session stops rendering through Stop, Park, completion or teardown
- **THEN** meters clear to Idle, a later Play binds a new pass, and no reading from the retired pass reappears

#### Scenario: Powered session after a Score

- **WHEN** a Score parks or completes while Project Audio stays powered
- **THEN** meters stay active for the live render under a new pass that shows no reading from the Score

#### Scenario: Live Orchestra has no mixer meters

- **WHEN** a Scheduled session admits a live Orchestra, which requires the mixer to be disabled
- **THEN** no meter layout is configured and the metering request does not prevent instrument replacement

#### Scenario: Engine publishes no meter frame

- **WHEN** the running engine publishes no meter frame for the session
- **THEN** the panel reports metering unavailable, presents no fabricated samples and playback continues

## MODIFIED Requirements

### Requirement: Routed Send amount preview

On a routed live mixer session, dragging a Send amount SHALL be heard before commit through `MIXER_ROUTING_CONTROL`, while gates and Send toggles remain ordering barriers for routing revisions.

#### Scenario: Preview then commit

- **WHEN** a Send amount is previewed and then committed
- **THEN** preview control writes precede the committed routing revision and the committed graph carries the final amount

#### Scenario: Preview cannot overtake a barrier

- **WHEN** a mute or Send toggle is queued or unconfirmed
- **THEN** no preview control write is delivered until that barrier is confirmed

#### Scenario: Refused preview

- **WHEN** the engine refuses any preview control write, including one after earlier writes of the same gesture were accepted
- **THEN** the preview ends with a notice, history is unchanged and every previewed Send returns to its committed amount

#### Scenario: Refused restore

- **WHEN** the engine keeps refusing to restore a previewed Send
- **THEN** Blue stops retrying after a fixed limit and tells the user that the sounding amount can differ until the next Play

#### Scenario: Superseded revision

- **WHEN** the engine applies a routing revision that a newer edit has already superseded
- **THEN** later previews and restores start from the amounts of the applied revision

## REMOVED Requirements

### Requirement: Meters on shared playback

**Reason**: It claimed shared meters for Score playback whose enabled mixer always requires the ordinary writer, and for live Orchestra, which requires a disabled mixer.

**Migration**: Use "Mixer meters for each playback writer", which describes where each writer supplies readings.
