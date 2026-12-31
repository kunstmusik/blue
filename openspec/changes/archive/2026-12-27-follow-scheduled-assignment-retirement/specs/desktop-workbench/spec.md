## ADDED Requirements

### Requirement: Follow scheduled assignment retirement

On an eligible scheduled Score with a supported single GenericInstrument, Blue SHALL request retirement of the original assignment on clearing Use or removing it and request restoration when that same owner returns. A confirmed retirement MUST preserve existing releases, the original Mixer path and playback ownership. An incompatible or refused change MUST remain authored without being reported as applied. Ordinary routed Score playback retains its compiled-assignment fallback.

#### Scenario: Disable and undo during a held voice

- **WHEN** the composer disables the assignment, waits for acknowledgement and undoes the edit
- **THEN** no attack begins for that assignment during confirmed retirement and only later attacks resume
- **AND** the original voice continues without starting again

#### Scenario: Simultaneous source edits

- **WHEN** there is an unconfirmed source draft, a separate assignment reuses the number or an old session completes
- **THEN** a structural operation cannot install draft text or transfer note ownership
- **AND** only an explicit Apply to Audio can replace the sounding source

#### Scenario: Refused or unconfirmed transition

- **WHEN** the engine is incompatible, a request is stale or a transition is refused
- **THEN** the project edit and history remain available, and Blue reports any change still waiting for Play
- **AND** unresolved delivery retires the uncertain pass
