## ADDED Requirements

### Requirement: Per-project compatibility reporting

Blue SHALL report individual load, canonical reload and disk and realtime generation results by path and original digest.

#### Scenario: Original identities

- **WHEN** an optional report is requested
- **THEN** the 134 original paths are tied to the 77 distinct digests and live comparisons preserve the individual results

#### Scenario: Changed outcome

- **WHEN** two original results differ despite unchanged aggregate counts
- **THEN** the manifest check diagnoses the affected entries
