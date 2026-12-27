## ADDED Requirements

### Requirement: Automate a routed Send present at startup

An engine advertising `live-mixer-startup-send-automation-v1` SHALL provide an automation endpoint for each validated Send in the initial routed Mixer graph and in each accepted successor containing that same owner.

#### Scenario: Confirm the amount before performance

- **WHEN** the host installs a valid curve on a routed Send before the first block
- **THEN** the first processed block uses that value and an eligible routing revision retains the curve on the same Send

#### Scenario: Retire the original target

- **WHEN** a routing change fails or retires the original Send
- **THEN** failure keeps the confirmed route intact and a retired target cannot redirect its curve to another Send
