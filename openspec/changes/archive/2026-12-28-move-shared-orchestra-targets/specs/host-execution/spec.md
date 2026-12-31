## ADDED Requirements

### Requirement: Move a shared assignment into a reserved number

A qualified shared-number move SHALL preserve original owner and writer identity, pending drafts and old releases and either install the known source atomically or leave the confirmed state unchanged.

#### Scenario: Move and restore

- **WHEN** the admitted assignment is renumbered to its reserved, vacant and compatible target and subsequently restored
- **THEN** only the current public target admits new attacks, the existing releases continue and the Mixer remains after all voices

#### Scenario: Unproven transition

- **WHEN** a destination is occupied or unreserved, or an old event would silently change ownership
- **THEN** the operation cannot be reported as an applied move
