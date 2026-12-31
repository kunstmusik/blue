## ADDED Requirements

### Requirement: Historical Audio Layer Groups

The loader SHALL normalize Score audioLayerGroup elements to typed trackLayerGroup elements, preserving existing unambiguous identities, default height, Track metadata, parameters, clips and canonical Track contents. Invalid legacy shapes MUST fail before publication.

#### Scenario: Mixed transitional containers

- **WHEN** a group contains tracks, audioLayers and direct audioLayer or layer children
- **THEN** canonical entries precede wrapped legacy entries followed by direct entries, preserving order within each set and producing stable XML on reload.

#### Scenario: Identity allocation

- **WHEN** a legacy ID is empty or already reserved
- **THEN** the loader assigns the first available migrated-group-N or migrated-track-N using separate counters starting at one after reserving canonical Score IDs, later authored identities and mixer associations. Ambiguous linked duplicates fail before publication.

#### Scenario: Unrepresentable legacy content

- **WHEN** a legacy layer carries a nonempty processor chain or a wrapper contains unknown data
- **THEN** the candidate fails at the original path and the previous document remains intact.

#### Scenario: Existing Rust Track extensions

- **WHEN** a typed Track contains an AudioFile or nested timeline directly or via an Instance
- **THEN** Rust preserves it and warns about the Electron restriction. Launcher cells retain their separate acceptance rules.
