## ADDED Requirements

### Requirement: Reversible UDO declaration conversion

The project SHALL convert supported Classic and Modern UDO declarations by key while retaining their callable signature, body semantics and comments on native and WASM.

#### Scenario: Convert and replay

- **WHEN** a Classic UDO with a supported xin line is converted to Modern
- **THEN** the arguments appear in its declaration and undo restores the exact original definition and key

#### Scenario: Preserve an unsupported definition

- **WHEN** a conversion would lose a default or ambiguous input binding
- **THEN** the command reports a diagnostic and leaves the document and history unchanged
