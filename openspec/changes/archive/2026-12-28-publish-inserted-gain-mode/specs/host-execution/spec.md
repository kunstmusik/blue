## ADDED Requirements

### Requirement: Deliver paired automatic and fixed values on one confirmed Score insert

The serial host SHALL confirm the current inserted gain, ordinary Score pass and mode projection before delivering amount and mode in one private update. Only acknowledgement SHALL advance the sounding mode.

#### Scenario: Release and restore during sustained playback

- **WHEN** a confirmed inserted gain loses its automation assignment and Undo restores it
- **THEN** both channels ramp to the fixed amount over ten milliseconds on release
- **AND** both resume the original curve on a common elapsed Score block, without replacing the processor

#### Scenario: Superseded mode or regressed clock

- **WHEN** a newer revision already matches the confirmed mode and line
- **THEN** it fences the older request without sending an unnecessary update
- **AND** a clock earlier than the confirmed Mixer installation cannot authorize a later change

#### Scenario: Refusal or uncertainty during mode delivery

- **WHEN** the owner is stale or a mode change is refused
- **THEN** the prior private writer remains authoritative
- **AND** an uncertain outcome stops further delivery without retrying or granting generic manual access
