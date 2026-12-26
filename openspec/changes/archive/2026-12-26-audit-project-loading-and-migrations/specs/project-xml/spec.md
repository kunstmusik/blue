## ADDED Requirements

### Requirement: Project migration coverage and release gate

Project compatibility evidence SHALL map each historical upgrade and reusable loader to its Rust owner, order, tested representations and unresolved cases. A known supported input that loses authored data or cannot load MUST block a parity claim until resolved or explicitly dispositioned by the owner.

#### Scenario: Independent legacy input

- **WHEN** a Java or TypeScript supported artifact fails outside the bundled corpus
- **THEN** record a reproducible case, first failing path and follow-on diagnostics, then verify the correction on original and reloaded data across Rust targets.

#### Scenario: Combined upgrades

- **WHEN** a project mixes graph upgrades with historical standalone content
- **THEN** test graph ordering, shared class normalization, identity and reference preservation, failure atomicity and repeat-save stability independently of playback.

#### Scenario: Reference output cannot reopen unchanged

- **WHEN** a positive widget font would round to zero or an automation Line point would change again on reload
- **THEN** preserve the exact positive size and refuse an unstable automation conversion at its source before publication. A rejected edit or replacement leaves the active project and history intact.
