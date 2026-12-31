## MODIFIED Requirements

### Requirement: Mixer meters for each playback writer

The workbench SHALL show run-scoped mixer meters whenever metering is requested. Powered Project Audio and shared Scheduled and Track audio Scores SHALL read them from their shared session. Every other metered Score SHALL keep the ordinary meter windows.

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

- **WHEN** a Scheduled session admits a live Orchestra with its Mixer disabled
- **THEN** no meter layout is configured and the metering request does not prevent instrument replacement

#### Scenario: Live Orchestra with a direct stereo strip

- **WHEN** a scheduled GenericInstrument uses a qualified direct stereo Mixer strip without meters
- **THEN** the Mixer follows the private voice bank and the desktop retains the unmetered writer for fader and gate edits
- **AND** an enabled meter layout uses the metered Score route instead of claiming live replacement

#### Scenario: Engine publishes no meter frame

- **WHEN** the running engine publishes no meter frame for the session
- **THEN** the panel reports metering unavailable, presents no fabricated samples and playback continues

#### Scenario: Metered shared Score

- **WHEN** the user enables meters and plays an eligible Scheduled or Track audio Score with an enabled mixer
- **THEN** the shared session plays it and supplies the readings for the active pass
