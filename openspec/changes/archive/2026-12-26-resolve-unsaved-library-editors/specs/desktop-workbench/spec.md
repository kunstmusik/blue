## ADDED Requirements

### Requirement: Resolve library drafts before retiring a project owner

The desktop SHALL count active and parked dirty library editors once per owner and offer Save All, Discard or Cancel separately from project file decisions before closing a project or window, quitting or replacing the project through Revert.

#### Scenario: Save editors

- **WHEN** Save All succeeds for the current editors
- **THEN** user resources are saved in library storage and shared definitions through project history
- **AND** Blue continues the original operation with any project decision still required

#### Scenario: Discard or cancel

- **WHEN** Discard is confirmed for the current editors
- **THEN** Blue abandons those drafts without writing them and continues the original operation
- **AND** Cancel instead preserves all drafts and stops the operation

#### Scenario: Unresolved work

- **WHEN** a reply is stale, a write is pending or uncertain, or a save fails or conflicts
- **THEN** Blue stops the transition, preserves unresolved edits and does not automatically retry any write
