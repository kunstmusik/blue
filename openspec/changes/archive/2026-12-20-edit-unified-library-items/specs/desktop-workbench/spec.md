## ADDED Requirements

### Requirement: User library editing and organization

The desktop SHALL organize user libraries and edit detached instrument, UDO, effect and SoundObject items with explicit save and revert and revision-checked publication.

#### Scenario: Organize entries

- **WHEN** a composer creates, renames, duplicates or removes an eligible entry
- **THEN** the operation is validated by the shared repository, the tree refreshes and independent items remain independent

#### Scenario: Keep drafts distinct

- **WHEN** a composer edits an item and changes selection or closes its panel
- **THEN** the desktop keeps the unsaved work recoverable until saved or discarded explicitly

#### Scenario: Handle competing writers

- **WHEN** two windows edit the same saved revision
- **THEN** the later stale write cannot overwrite the earlier save and its draft stays available
