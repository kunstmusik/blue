## ADDED Requirements

### Requirement: Layer and group context actions

Score headers and spacers SHALL expose commands scoped to their current owner and confirm destructive changes before publication.

#### Scenario: Context on a selected block

- **WHEN** a contiguous block is targeted on one of its selected rows
- **THEN** Push moves the block one valid sibling position, Add requires one row and Remove previews the entire selection

#### Scenario: Nested editing

- **WHEN** a composer inserts above or below a same-name row in an open PolyObject
- **THEN** only that container changes and the root group commands cannot delete its owner

#### Scenario: Group command

- **WHEN** a group has no layers
- **THEN** its spacer still offers append and supported group management

#### Scenario: Abandoned removal

- **WHEN** confirmation is cancelled or its captured frame, revision, scope or selection changes
- **THEN** no removal runs and no subsequent row inherits the target

#### Scenario: Pattern source access

- **WHEN** a Pattern header opens its menu
- **THEN** Edit Sound Object precedes Add, no height menu appears and Properties and Edit Sound Object both reach the owning source
