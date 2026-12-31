## ADDED Requirements

### Requirement: Reliable pass errors and preference failure reporting

The desktop SHALL match structured pass failures to their run and count and SHALL inform users of preference publication failures without committing unverified settings.

#### Scenario: Independent wording

- **WHEN** the engine changes its message while the typed failure still matches
- **THEN** the client classifies the completed pass correctly and preserves unrelated errors

#### Scenario: Prior peer

- **WHEN** a peer lacks typed details
- **THEN** legacy terminal errors continue to work

#### Scenario: Preference write blocked

- **WHEN** a write fails and a later attempt succeeds
- **THEN** failure is observable, bounded and can be resolved without losing other writers’ settings
