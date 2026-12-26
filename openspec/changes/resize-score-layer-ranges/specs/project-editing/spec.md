## ADDED Requirements

### Requirement: Batch layer heights and group defaults

A height operation SHALL validate all keys and values before publishing one reversible change, preserving the exact stored representation on undo.

#### Scenario: Explicit default

- **WHEN** a new group preset is chosen
- **THEN** existing heights stay unchanged, new rows use the preset and Apply Default resets all eligible rows in one step

#### Scenario: Rejected custom value

- **WHEN** a height is fractional, outside 22–660 or targets a missing row
- **THEN** the document, revision and history remain unchanged

#### Scenario: Same height

- **WHEN** a command repeats the same stored values
- **THEN** no undo step is added and redo remains available
