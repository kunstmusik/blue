## ADDED Requirements

### Requirement: Atomic edits to groups of score phrases

Native and WASM documents SHALL support validated batch movement, removal and detached copy and paste of GenericScore phrases. Moves SHALL preserve keys and relative timing to the precision of each authored unit, paste SHALL allocate fresh keys, and undo SHALL restore sibling and audio clip order and stable identities.

#### Scenario: Transfer and restore

- **WHEN** a composer moves selected phrases to different layers by one shared time and layer offset
- **THEN** one history step moves the group and undo restores the original placements, ordering and selection

#### Scenario: Paste after cut

- **WHEN** a composer cuts several phrases and pastes at an eligible beat and row
- **THEN** new phrases retain the relative spacing of the detached material without sharing runtime identities

#### Scenario: Invalid member

- **WHEN** a member, revision, timing or destination is invalid
- **THEN** the entire edit fails without partial publication or loss of redo

## MODIFIED Requirements

### Requirement: Target-bound drafts

Switching the active text editor away from a pending draft SHALL require an explicit decision. Selection and draft state MUST remain outside canonical XML. Draft buffers MUST remain outside history. Selection alone MUST NOT create a history entry. A committed score edit MAY retain the selected keys before and after the edit as desktop undo metadata.

#### Scenario: Cancelled switch

- **WHEN** a user cancels switching away from a modified score
- **THEN** the original target, text and focus remain and no history entry is added
