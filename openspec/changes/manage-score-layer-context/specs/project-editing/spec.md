## ADDED Requirements

### Requirement: Atomic layer removal and nested structure

The document SHALL validate complete structural edits against stable owners, preserve surviving keys and restore removed descendants and links in one inverse.

#### Scenario: Protected range

- **WHEN** any targeted descendant or linked resource prevents removal
- **THEN** the entire operation fails without changing keys, content, revision or redo

#### Scenario: Empty groups

- **WHEN** confirmed removal empties two eligible root groups
- **THEN** the explicit keep or remove choice applies atomically and undo restores both groups, their children and original order

#### Scenario: Nested move

- **WHEN** two successive siblings are pushed inside a nested owner
- **THEN** their order and placement references survive commit, undo and redo

### Requirement: Apply a layer color to immediate items

The command SHALL update only differing colors of directly targeted items on the clicked row or its single Pattern source, in one reversible operation.

#### Scenario: Nested content and other selected rows

- **WHEN** a clicked layer contains a PolyObject and another layer is selected
- **THEN** the PolyObject itself can change color while its descendants and the other layer remain unchanged

#### Scenario: No changes or unsupported target

- **WHEN** all colors already match or the final differing target is unsupported
- **THEN** matching colors produce a no-op and an unsupported target rejects the entire batch, preserving all colors, revision and redo
