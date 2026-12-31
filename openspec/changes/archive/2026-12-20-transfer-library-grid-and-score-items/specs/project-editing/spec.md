## ADDED Requirements

### Requirement: Clip transfers contract

The project SHALL support clip transfers with validated project identities. Resolve the source and target at commit. Use independent copies with new identities and one atomic history entry per transfer. Preserve intentional references and isolate SQLite writes. Cancel stale drags and previews on replacement.

#### Scenario: Apply clip transfers

- **WHEN** a composer confirms a supported transfer
- **THEN** the independent destination survives save and undo removes the complete transfer

#### Scenario: Reject stale clip transfers actions

- **WHEN** a scene pass collides with authored material or the target changes
- **THEN** no partial placement or displaced material is published
