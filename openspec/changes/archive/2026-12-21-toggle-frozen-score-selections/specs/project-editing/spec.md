## ADDED Requirements

### Requirement: Atomic score selection freeze and restoration

Blue SHALL apply one reversible operation for a selection of distinct eligible placements using the same document, revision and history state.

#### Scenario: Mixed actions

- **WHEN** the selection contains frozen and eligible unfrozen objects
- **THEN** each object toggles once and one undo restores the selection contents

#### Scenario: Invalid target

- **WHEN** any target is duplicated, stale or unsupported
- **THEN** the entire operation fails without a partial replacement
