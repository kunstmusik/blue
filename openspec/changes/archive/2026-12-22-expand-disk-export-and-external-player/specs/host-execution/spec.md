## ADDED Requirements

### Requirement: Disk render argument planning

The desktop host SHALL plan disk render arguments from Program Settings, then project message flags and advanced options, then the managed output path. Project options SHALL NOT redirect the managed output.

#### Scenario: Normal render

- **WHEN** a project has advanced disk options
- **THEN** they follow the program flags and message level and precede the managed output

#### Scenario: Complete override

- **WHEN** a project enables the complete disk override with an output file
- **THEN** its options replace the program flags and the named output is still staged, validated and published without overwriting

#### Scenario: Invalid override

- **WHEN** an override has no output file, names a realtime device or has an unterminated quote
- **THEN** Blue reports the problem before starting the engine

### Requirement: Staged output for each container

The desktop host SHALL validate every rendered container in private staging before exclusive publication.

#### Scenario: Incomplete audio

- **WHEN** a managed render leaves an empty, truncated or mismatched file
- **THEN** no destination is published and staging is removed

#### Scenario: Cancelled render

- **WHEN** the user cancels a render in any container
- **THEN** the engine stops and no destination appears

#### Scenario: Freeze output

- **WHEN** a user freezes while another disk format is configured
- **THEN** Freeze still produces validated PCM16 WAV
