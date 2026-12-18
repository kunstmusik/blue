## ADDED Requirements

### Requirement: Bundled project interchange

The portable reader SHALL support the historical and current forms needed by the bundled project inventory. Typed owners MUST preserve dropdowns, subchannel dropdowns, file selectors, line widgets, line and tracker objects, ObjectBuilder and Sound migrations, tuning, Python and switch processors, ordered layer parameter IDs and empty arrangements. Reusable class rules MUST also apply to standalone loads. Readers MUST validate members before publication and never execute embedded code.

#### Scenario: Bundled originals

- **WHEN** native and WASM clients read the original bundled projects without a preparatory conversion
- **THEN** the validated projects survive history copy and canonical save and reopen, and the TypeScript reference can read and save the same content

#### Scenario: Zero instruments

- **WHEN** a valid arrangement contains no assignments
- **THEN** it stays empty through reload and callers requiring an instrument can detect absence without fabricating a project entry

#### Scenario: Invalid nested data

- **WHEN** a widget, processor or object contains an unexpected member or invalid typed value
- **THEN** the reader identifies the original location, rejects the candidate and preserves the prior document
