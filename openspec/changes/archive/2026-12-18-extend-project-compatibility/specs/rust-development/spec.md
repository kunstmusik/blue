## MODIFIED Requirements

### Requirement: Read-only project inventory

The scan MUST compare both licensed example trees without rewriting files or executing guest code. It SHALL report original and normalized acceptance separately, verify TypeScript reload and history copy stability, compare native and Node WASM outcomes and fail on any rejection or lost coverage. Full verification MUST also compare Chromium WASM diagnostics, saves and reloads.

#### Scenario: Repeated source

- **WHEN** several example paths contain identical bytes
- **THEN** all paths appear in the inventory and the unique count includes the content once

#### Scenario: New failure

- **WHEN** either original or normalized XML fails an import, cross-read or stability check
- **THEN** verification fails and identifies the input

#### Scenario: Existing gap resolved

- **WHEN** a rejected project becomes loadable
- **THEN** native and WASM saves and reloads must agree before the success is counted

#### Scenario: Generated identities

- **WHEN** separate TypeScript loads allocate different absent IDs
- **THEN** comparison may align only those generated attributes and MUST preserve authored IDs, relationships and all other canonical content
