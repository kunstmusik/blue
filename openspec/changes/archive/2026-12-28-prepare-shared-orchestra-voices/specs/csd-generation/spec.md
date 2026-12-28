## ADDED Requirements

### Requirement: Prepare explicit instrument changes for a shared launcher

The compiler SHALL prepare eligible shared Orchestra revisions separately from ordinary scheduled Score playback, maintaining the launcher’s public target identity, Mixer ownership and processor order.

#### Scenario: Prepare one dry numeric instrument

- **WHEN** a matching shared launcher and Mixer are prepared for a supported numeric GenericInstrument
- **THEN** the companion reserves private voice addresses, preserves public note addressing and places the running Mixer after every voice
- **AND** a candidate body for the same owner can be prepared without replacing the installed program or changing project content

#### Scenario: Refuse another writer

- **WHEN** a candidate refers to another assignment, generation, Mixer owner or incompatible dependency
- **THEN** preparation refuses the mismatch without reusing the old writer for a new owner or executing scripts
