## ADDED Requirements

### Requirement: Update core piano roll properties

A placed roll SHALL expose its authored instrument, template, scale name, base frequency, pitch generation method and transposition. A named patch SHALL change all editable values atomically at the captured document, revision and target, preserving ratios, note data and runtime identities.

#### Scenario: Change pitch output and replay

- **WHEN** the user changes the instrument, template, base frequency, pitch generation or transposition
- **THEN** a changed operation advances one revision and supports exact undo and redo
- **AND** the projection, XML and both CSD profiles agree with live TypeScript on the covered examples, including after reload, across native Rust and WASM

#### Scenario: Preserve explicit note overrides

- **WHEN** changing the roll template would make an explicit note override indistinguishable from inheritance after XML reload
- **THEN** the editor diagnoses the collision and leaves the roll and history unchanged

#### Scenario: Reject invalid properties and preserve redo

- **WHEN** validation fails, a request is stale or the values are unchanged
- **THEN** no partial edit, revision change, redo loss or compilation cancellation occurs
- **AND** valid edits do not require running an engine
