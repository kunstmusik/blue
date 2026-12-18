## ADDED Requirements

### Requirement: Creating, duplicating and deleting score phrases

A composer SHALL be able to create, duplicate and delete individual GenericScore placements on supported sound layers. Each operation MUST preserve unrelated contents and remain independently reversible.

#### Scenario: Empty layer

- **WHEN** a composer adds the first GenericScore
- **THEN** the new phrase is selectable and editable and can be removed by undo

#### Scenario: Independent duplicate

- **WHEN** a composer changes the copied phrase
- **THEN** the original phrase keeps its text, position and key

#### Scenario: Delete and undo

- **WHEN** a selected phrase is deleted and restored
- **THEN** its exact identity and position return and no draft writes into another phrase

#### Scenario: Create on a snapped grid

- **WHEN** the composer adds a phrase between grid lines with snap enabled
- **THEN** its local start is the preceding grid position and its color matches the layer

#### Scenario: Interrupted menu

- **WHEN** the document, draft or navigation changes before a menu choice
- **THEN** the old choice cannot modify the project

#### Scenario: XML size and depth

- **WHEN** a new placement would exceed the supported XML nesting depth
- **THEN** the unsupported insertion is rejected before the layer or its keys change
- **AND** if later edits exceed the XML reader's aggregate limits, desktop and WASM publication fail without replacing the file or advancing a savepoint
