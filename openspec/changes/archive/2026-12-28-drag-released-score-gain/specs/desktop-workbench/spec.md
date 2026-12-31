## ADDED Requirements

### Requirement: Hear a provisional drag on the released Score gain

The desktop SHALL keep provisional values of a released inserted Score gain separate from its committed amount and automation, with authority limited to the confirmed processor and current playback pass.

#### Scenario: Commit or cancel the current drag

- **WHEN** a composer previews several values on the same released gain
- **THEN** committing the last value does not briefly restore the old amount
- **AND** cancelling restores the confirmed sound without a history edit

#### Scenario: A control becomes stale

- **WHEN** a preview is refused or loses its owner during a transition
- **THEN** only the active gesture may request further delivery
- **AND** stale values cannot reach a restored line or replacement processor
