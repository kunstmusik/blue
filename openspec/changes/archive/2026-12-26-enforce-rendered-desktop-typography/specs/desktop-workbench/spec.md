## ADDED Requirements

### Requirement: Resolved desktop text and workspace labels

The desktop SHALL apply the seven Blue roles to the rendered text, including nested children. At Actual Size the application floor SHALL remain 11 logical units and the layout rem 16. App zoom SHALL scale type and leading together once. Authored BSB text and geometry SHALL remain independent.

#### Scenario: Resolve inherited text

- **WHEN** ordinary rendered tests visit window roots, empty, error and recovery content, dialog and popup samples
- **THEN** unclassified content uses Body 13/16 and tests check the inner size, line height, weight, family and inherited color even under a conflicting parent

#### Scenario: Compare timing rows

- **WHEN** normal or compact Score headers show Use Tempo or BPM, Time Signature or Meter and Markers
- **THEN** each label uses muted Callout 12/15 and the checkbox keeps its accessible name and operates only while enabled

#### Scenario: Navigate workspace commands

- **WHEN** a user opens an in-window menu or selects dock, Source or CSD tabs
- **THEN** Blue-rendered menu titles, ordinary commands and closable and fixed tab titles use Body 13/16, shortcuts use Callout 12/15 and focus, activation and close behavior remain intact

#### Scenario: Retain native menu semantics

- **WHEN** the toolkit only exposes a check state or submenu through its built-in label
- **THEN** Blue preserves the named checked and unchecked state and submenu navigation, and tracks the remaining size difference in the desktop evidence
