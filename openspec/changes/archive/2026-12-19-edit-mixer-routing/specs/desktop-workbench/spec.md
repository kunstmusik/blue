## ADDED Requirements

### Requirement: Mixer output and return commands

The Mixer SHALL offer Add Subchannel, inline rename, removal and output selection. The UI and document SHALL agree about legal targets.

#### Scenario: Manage a bus

- **WHEN** a user adds a return, renames it by keyboard and removes it
- **THEN** the new strip has an available default name and routes to Master. Escape cancels a rename. Successful deletion returns focus to an adjacent return or the add control

#### Scenario: Failed or obsolete action

- **WHEN** a menu, name editor or removal prompt has an invalid route, competing draft, changed project, changed revision or different owning frame
- **THEN** the action cannot write a stale target or lose an unsaved field. The current destination remains identifiable even when missing
