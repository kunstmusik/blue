## ADDED Requirements

### Requirement: Private Machine automation in Project Audio

Project Audio SHALL use the compiler's explicit private binding metadata when preparing supported Machine controls. Each playback pass owns its private controls. They SHALL remain inaccessible to manual project channel writes.

#### Scenario: Shared parameter name

- **WHEN** several placements have the same parameter ID and an authored control resembles a generated ID
- **THEN** each qualified envelope drives its own voice and public control updates keep the private schedules intact

#### Scenario: Unsupported curve projection

- **WHEN** the pass cannot project a private curve without changing its meaning
- **THEN** preparation fails with a diagnostic before starting the engine
