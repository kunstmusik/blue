## ADDED Requirements

### Requirement: Pattern cell clipboard and source commands

Pattern grid commands SHALL transfer active offsets independently of Score objects and open properties for the owning source.

#### Scenario: Inactive cell

- **WHEN** the menu targets an empty cell
- **THEN** Cut, Copy and Delete are disabled, Paste requires a pattern shape and Properties targets the row source

#### Scenario: Atomic cut

- **WHEN** a cut is rejected after its row has been removed
- **THEN** the previous clipboard remains usable and no other row is cleared

#### Scenario: Relative paste

- **WHEN** a shape extends beyond the last destination row
- **THEN** only valid unique offsets within that group activate in one reversible command and unrelated cells remain untouched

#### Scenario: Clipboard isolation

- **WHEN** a user copies a cell, undoes a deletion and pastes to another row
- **THEN** the active flag transfers without replacing either source or changing the independent object clipboard

#### Scenario: Same-name sources

- **WHEN** an active or empty cell on a same-name GenericScore or non-Generic row opens Properties
- **THEN** the target matches Edit Sound Object on that header or explicitly reports the unsupported editor without retargeting
