## MODIFIED Requirements

### Requirement: Reader ownership for a launched audio bin

The host SHALL require the project audio grant and confirmed shared reader support before publishing a one-shot or looping bin.

#### Scenario: Reader lifetime

- **WHEN** a source changes before publication or Stop races preparation
- **THEN** the stale binding cannot start or leak and a later authorized launch prepares fresh bytes

#### Scenario: Confirmed launch

- **WHEN** a prepared one-shot begins
- **THEN** only its bound excerpt sounds and the reader is retired after its last engine use

#### Scenario: Repeated excerpt

- **WHEN** the active Loop cell crosses its period
- **THEN** the managed launcher restarts the bound excerpt at its selected offset without opening the source again

#### Scenario: Revoked launch

- **WHEN** the grant is withdrawn during playback
- **THEN** another launch using the old grant is refused and Track Stop remains available

#### Scenario: Explicit From Start on an active clip

- **WHEN** a fresh From Start reservation targets an already playing instance on its own or in a scene
- **THEN** the native session preflights the whole group and releases each replaced reader or voice once before starting the new cycle on the common boundary
- **AND** unrelated Tracks and Score keep their current phase, and inspecting the same command again does not start a second cycle
