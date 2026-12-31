## ADDED Requirements

### Requirement: Standalone library opcode conversion

Blue SHALL allow conversion between Classic and Modern syntax in the library draft and derive recursive completion from that draft alone.

#### Scenario: Convert in a draft

- **WHEN** a valid signature changes style
- **THEN** the converted source stays in the draft until explicit Save

#### Scenario: Invalid conversion

- **WHEN** conversion would lose a signature or body
- **THEN** the previous style and draft stay available

#### Scenario: Isolated completion

- **WHEN** a project also contains declarations
- **THEN** only the detached library declaration supplies the local UDO context
