## ADDED Requirements

### Requirement: Keep inserted processors attached to their owners

The host SHALL validate processor ownership, allocation limits and physical positions against the acknowledged route. A retirement SHALL remove its writer. A new copy or restoration SHALL have independent state.

#### Scenario: Reject a partial substitution

- **WHEN** a proposed effect cannot be prepared at the requested position or the request is stale
- **THEN** the previous confirmed rack and paths stay in force
- **AND** an unrelated command cannot install the declined insert

#### Scenario: Restore an eligible insert

- **WHEN** an admitted insert is removed and restored
- **THEN** measured output distinguishes the restored signal from the removed one and the previous token cannot write to it
