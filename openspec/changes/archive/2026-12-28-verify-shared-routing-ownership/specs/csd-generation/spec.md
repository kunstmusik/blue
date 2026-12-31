## ADDED Requirements

### Requirement: Separate shared strip labels from running ownership

The shared Mixer SHALL preserve the linked Track owner across a group label change and distinguish each running incarnation of a removed and restored Subchannel.

#### Scenario: Rename a group and reopen the project

- **WHEN** a linked group is renamed, restored with history and saved under the new name
- **THEN** the reopened strip and its controls remain linked to the original Track and routing target

#### Scenario: Restore a removed destination

- **WHEN** a supported Subchannel is removed during shared playback and the removal is undone
- **THEN** the main output uses its fallback until restoration
- **AND** a retired preview cannot take control of the restored destination or supply its meter reading
