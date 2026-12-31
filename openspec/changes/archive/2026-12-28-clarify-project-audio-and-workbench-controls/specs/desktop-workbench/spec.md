## MODIFIED Requirements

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
- **THEN** Blue-rendered menu titles and ordinary commands use Body 13/16, shortcuts use Callout 12/15, dock tabs and minimized rails use Callout 12/15 Semibold and focus, activation and close behavior remain intact

#### Scenario: Retain native menu semantics

- **WHEN** the toolkit only exposes a check state or submenu through its built-in label
- **THEN** Blue preserves the named checked and unchecked state and submenu navigation, and tracks the remaining size difference in the desktop evidence

## ADDED Requirements

### Requirement: Project Audio lifetime and confirmed changes

The desktop SHALL offer Render on Play by default and Always On through the Project Audio context menu and the shared realtime settings, independently of file edits and explicit power holds.

#### Scenario: Change lifetime

- **WHEN** the user opens the power menu with a secondary click
- **THEN** mark the saved choice and keep the primary action independent
- **AND** a dismissed menu or failed save does not start audio or change the stored preference

#### Scenario: Stop and reactivate

- **WHEN** the next eligible shared Score or Clips performance with managed input starts with Always On selected
- **THEN** keep the project engine ready across transport Stop, release a preference hold at a safe idle boundary under Render on Play and preserve an explicit manual hold
- **AND** preserve the normal Stop and live editing behavior of independent Score-only performances
- **AND** opening or recovering a project alone does not start playback or grant script access

#### Scenario: Compare with acknowledged sound

- **WHEN** the preset carries saved edits or a draft matches the confirmed startup or applied source
- **THEN** the preset flag alone never displays Modified, and an unchanged source does not appear modified
- **AND** retain Update for preset edits and pending status for an outstanding application

### Requirement: Recognizable compact workbench controls

The desktop SHALL separate inactive dock tabs and expose control state without using an idle focus outline.

#### Scenario: Dock tabs at rest and on hover

- **WHEN** a user scans and hovers adjacent dock tabs
- **THEN** show single dividers between inactive neighbors, preserve the selected tab edge and fit the compact close mark without shifting the label or neighboring tabs

#### Scenario: Check chain and keyboard routing

- **WHEN** a group or layer contains no note processors
- **THEN** show a quiet N control matching the other layer actions and distinguish a populated chain with a visible mark
- **AND** expose Virtual Keyboard routing as a dropdown with Focused Target and Direct Channel, identifying the selected mode

### Requirement: Stable library search presentation

Libraries SHALL retain the previous view while searching and publish only current results.

#### Scenario: Type and clear

- **WHEN** the query changes rapidly
- **THEN** retain visible rows without permitting stale actions and delay busy feedback for slow searches without changing layout
- **AND** clearing restores browsing and superseded replies cannot replace it
