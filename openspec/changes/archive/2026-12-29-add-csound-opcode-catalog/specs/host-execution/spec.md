## ADDED Requirements

### Requirement: Installed opcode listing

Blue Engine SHALL list the opcode names, argument types and deprecated flags of the selected Csound library on request, without starting a performance or opening a device. The host SHALL request the listing only from an engine that reports the capability and SHALL limit its time and size.

#### Scenario: Supported engine

- **WHEN** the host requests the opcodes of an available Csound library
- **THEN** it receives the names and argument types that the library reports

#### Scenario: Ordinary probe

- **WHEN** the probe runs without the opcode option
- **THEN** its report contains no opcode list

#### Scenario: Older engine

- **WHEN** the engine does not report the opcode listing capability
- **THEN** the host reports the listing as unavailable and does not pass the option

#### Scenario: Unusable report

- **WHEN** the listing times out, exceeds the size limit or is malformed
- **THEN** the host rejects the whole listing and ends the engine process
