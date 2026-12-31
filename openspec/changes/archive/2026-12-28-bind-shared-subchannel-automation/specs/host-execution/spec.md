## ADDED Requirements

### Requirement: Bind saved Subchannel level to the shared clock

An eligible saved Subchannel level SHALL follow the shared transport before the first audible block alongside both Send curves. Unsupported combinations SHALL fail admission without exposing an unintended manual value.

#### Scenario: Start and reposition

- **WHEN** a qualified project starts or changes position
- **THEN** the compiled level and both independently owned Sends use the current project beat

#### Scenario: Clock while parked

- **WHEN** managed input sounds before the first launch or after the shared transport parks
- **THEN** an explicitly negotiated lane follows the same Mixer beat as the Sends, while an unmarked candidate retains its existing Score-only behavior

#### Scenario: Competing update

- **WHEN** a refresh has a conflicting binding or attempts an unqualified write
- **THEN** the prior assignment remains protected or startup is refused before playback
