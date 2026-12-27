## ADDED Requirements

### Requirement: Change a parallel route under shared automation

The workbench SHALL preserve already confirmed independent shared automation when changing an eligible parallel path. It SHALL retain the running Clip and the Score transport clock without retriggering.

#### Scenario: Edit and undo during a Clip

- **WHEN** a separate Send is added, edited, undone or redone under an active shared curve
- **THEN** the Clip continues through the intended paths and the assigned control remains under the same automation until handback

#### Scenario: Unconfirmed ownership

- **WHEN** the proposal would use stale, pending, moved or unconfirmed control state
- **THEN** it cannot publish that state and the existing sound remains authoritative
