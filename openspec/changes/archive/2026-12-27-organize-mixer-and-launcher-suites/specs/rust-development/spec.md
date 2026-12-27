## ADDED Requirements

### Requirement: Keep substantial Rust tests beside their owners

Blue SHALL organize substantial Rust suites in neighboring test modules and keep their shared inputs local to the behavior that owns them. A small focused test MAY remain inline. Moving tests MUST preserve their coverage and account for name changes, filters, ignored cases and relative fixture paths.

#### Scenario: Reorganize the desktop engine suites

- **WHEN** the live Mixer and launcher suites are moved into sibling test modules
- **THEN** the discovered ordinary and ignored tests and the filters used by verification commands remain accounted for
- **AND** runtime visibility and playback behavior stay unchanged

#### Scenario: Simultaneous test captures

- **WHEN** more than one silent engine test allocates a capture directory
- **THEN** each owns a distinct new directory and leaves any existing path alone
