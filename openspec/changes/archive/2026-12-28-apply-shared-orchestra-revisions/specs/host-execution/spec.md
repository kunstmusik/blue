## ADDED Requirements

### Requirement: Apply an explicit shared Orchestra revision

The host SHALL admit only a matching shared Orchestra companion and use the current session, shared Score and Mixer identities when applying a qualified body change.

#### Scenario: A held note crosses an instrument update

- **WHEN** a supported source replacement is acknowledged during a held Clip
- **THEN** the original voice continues and eligible later attacks use the replacement
- **AND** the Mixer remains after the instrument voices in the same shared performance

#### Scenario: Declined or superseded request

- **WHEN** preparation is refused, belongs to another graph or is cancelled before publication
- **THEN** it is not recorded as the sounding body
- **AND** ambiguous results cannot trigger unverified retries

#### Scenario: Playback continues after adoption

- **WHEN** a later operation needs the sounding Orchestra version
- **THEN** it uses the confirmed revision including any observed initialization rollback
