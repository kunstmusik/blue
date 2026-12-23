## MODIFIED Requirements

### Requirement: Private Machine automation in Project Audio

Project Audio SHALL use the compiler's explicit private binding metadata when preparing supported Machine controls. Each playback pass owns its private controls. Only an edit of the owning Machine SHALL reach them. Manual project channel writes MUST NOT.

#### Scenario: Shared parameter name

- **WHEN** several placements have the same parameter ID and an authored control resembles a generated ID
- **THEN** each qualified envelope drives its own voice and public control updates keep the private schedules intact

#### Scenario: Unsupported curve projection

- **WHEN** the pass cannot project a private curve without changing its meaning
- **THEN** preparation fails with a diagnostic before starting the engine

#### Scenario: Identify the owner of a private channel

- **WHEN** interactive playback is compiled for repeated, linked and copied Machine placements
- **THEN** the plan identifies the source Machine, placement and parameter of each private channel and the generated text is unchanged

## ADDED Requirements

### Requirement: Machine with Score and Audio output and controls

Generation SHALL accept a Machine with Both output that has controls.

#### Scenario: Both output

- **WHEN** a Both Machine has a manual and an automated control
- **THEN** its notes are scheduled and its instrument reads both controls, matching Electron
