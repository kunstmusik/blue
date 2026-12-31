## ADDED Requirements

### Requirement: Isolate provisional writes on a released Score gain

The host SHALL keep provisional values of a released inserted Score gain separate from its committed amount and automation, with authority limited to the confirmed processor and current playback pass.

#### Scenario: Commit or cancel the current drag

- **WHEN** a composer previews several values on the same released gain
- **THEN** committing the last value does not briefly restore the old amount
- **AND** cancelling restores the confirmed sound without a history edit

#### Scenario: A control becomes stale

- **WHEN** a preview is refused or loses its owner during a transition
- **THEN** a failed restoration retires uncertain control authority
- **AND** stale values cannot reach a restored line or replacement processor
