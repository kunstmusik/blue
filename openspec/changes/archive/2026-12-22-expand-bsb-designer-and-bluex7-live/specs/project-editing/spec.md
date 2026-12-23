## ADDED Requirements

### Requirement: Dropdown item and line definition edits

The model SHALL edit BlueSynthBuilder dropdown items and Line Object lines through typed, undoable operations that store the same result as Electron and always reopen.

#### Scenario: Edit dropdown items

- **WHEN** an author adds, renames, changes, moves or removes a dropdown item
- **THEN** the item list matches Electron's for the same steps, the selected item keeps its identity and undo and redo restore each step

#### Scenario: Edit lines

- **WHEN** an author adds, renames, recolors, moves or removes a line, or changes its range or linked ends
- **THEN** XML and generated Csound match Electron's for the same final lines after save and reopen

#### Scenario: Narrow a line range

- **WHEN** a new range excludes existing points of a line
- **THEN** those points move to the nearest limit and the line stays editable

#### Scenario: Disabled automation

- **WHEN** an author removes an item from a dropdown whose automation is disabled
- **THEN** the stored curve does not prevent the removal

#### Scenario: Reference in use

- **WHEN** an edit would remove a line name or item that Csound code, a preset or automation still uses
- **THEN** the edit is refused with the reason and nothing changes

#### Scenario: Stale row

- **WHEN** an edit addresses an item or line that no longer matches
- **THEN** it is refused without changing another entry

### Requirement: Automated parameters in instrument transfers

Copying a BlueSynthBuilder instrument to a library and inserting it into a project SHALL keep each parameter's automation curve, points and enabled state under fresh project identities.

#### Scenario: Insert an automated instrument

- **WHEN** a library instrument with enabled automation is inserted into an arrangement
- **THEN** the inserted parameters have the same curves, generate the same automation in disk and realtime CSD and stay independent of the library copy

#### Scenario: Paste as a Machine

- **WHEN** the same instrument becomes a Machine
- **THEN** its automation is disabled and flat, as in Electron
