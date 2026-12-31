## ADDED Requirements

### Requirement: Direct literal Machine triggers in Blue Live

Blue SHALL prepare a direct Machine with Score output and literal Csound notes in a script-free Blue Live batch using enabled numbered Orchestra instruments. The batch SHALL preserve document identity and revision, use the usual managed note budget and leave authored cells unchanged.

#### Scenario: Select and repeat a literal cell

- **WHEN** a disabled direct Machine is triggered by ID, then enabled alongside other supported cells and repeated
- **THEN** selection prepares only that cell and the enabled batch follows column-major order
- **AND** the authored start and generated note times follow Live tempo without applying the root time behavior

#### Scenario: Resolve managed fields

- **WHEN** a literal Machine supplies quoted p-fields and a processor changes p1
- **THEN** quoted fields retain spaces and literal comment delimiters, and the authored p1 must be positive and numeric
- **AND** the processed p1 must name a nonempty enabled public numbered instrument from 1 through 32767, retaining its fractional instance suffix

#### Scenario: Keep the host and private voices isolated

- **WHEN** a requested Machine is nested, scripted, uses private output, names a generated voice or needs a host processor, or a literal Machine batch includes a scripted sibling
- **THEN** preparation rejects the entire batch before any host dispatch, even with existing grants
- **AND** an ineligible batch requests no script grant in either cell order and cannot execute inactive code or On Load

#### Scenario: Rejected or retired preparation

- **WHEN** an enabled Machine fails preparation or the powered input run ends
- **THEN** no partial or stale batch reaches the engine and failed preparation cannot arm Repeat
