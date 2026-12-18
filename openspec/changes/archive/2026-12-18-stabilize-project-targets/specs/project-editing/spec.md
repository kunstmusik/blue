## ADDED Requirements

### Requirement: Stable project target identity

The document SHALL keep a placed object's identity across sibling reorder and undo. New copies MUST receive fresh identities. Saving SHALL exclude editing identities.

#### Scenario: Repeated names

- **WHEN** two same-name objects trade positions and the second target receives a text change
- **THEN** only the originally addressed object changes and the timeline agrees with the target list

#### Scenario: Detached subtree

- **WHEN** a subtree is copied, removed and restored
- **THEN** the copy has independent descendant identities and undo restores the detached keys without recycling them on a new branch
