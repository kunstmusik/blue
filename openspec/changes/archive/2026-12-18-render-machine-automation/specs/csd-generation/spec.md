## ADDED Requirements

### Requirement: Automated private audio voices

The portable compiler SHALL allocate isolated voices for supported Audio Machine placements, including migrated Sound objects. It MUST map the authored controls to each sounding interval, merge supported local opcodes and leave the canonical project unchanged.

#### Scenario: Clipped audio placement

- **WHEN** playback or export begins within a supported automated Audio Machine
- **THEN** the compiler uses the interpolated value at that position and includes the remaining control points within the placement

#### Scenario: Repeated voice templates

- **WHEN** multiple placements use the same local opcode or parameter identity
- **THEN** each placement has independent controls and the orchestra resolves opcode definitions without collisions

#### Scenario: Unavailable context

- **WHEN** a placement needs unsupported timing or private resources
- **THEN** compilation returns an actionable diagnostic and the document remains reusable for subsequent edits and renders
