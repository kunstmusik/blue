## ADDED Requirements

### Requirement: Refresh authored Clips on a moved assignment

A moved shared owner SHALL admit a newly authored Clip attack at its confirmed destination only when document identity, owner, graph and target agree.

#### Scenario: Authored Clip

- **WHEN** an eligible Clip body is edited to address a moved instrument
- **THEN** the incremental compiler admits the new attack on the derived graph and the old number remains withdrawn

#### Scenario: Stale association

- **WHEN** the owner is replaced or the move is undone
- **THEN** a stale derived graph cannot authorize a different owner
