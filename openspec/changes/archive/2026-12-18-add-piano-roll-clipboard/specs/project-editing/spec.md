## ADDED Requirements

### Requirement: Paste a complete piano roll phrase atomically

The document SHALL copy selected notes in selection order into a detached native value and accept one typed paste operation on a placed roll, preserving intervals, durations, representable fields and template overrides. Each paste SHALL append its notes with distinct new identities and undo or redo in one step.

#### Scenario: Reuse a phrase

- **WHEN** a selected phrase with differing starts, field values and a template override is pasted on a valid beat and pitch
- **THEN** the earliest start and first selected pitch anchor the result, and previously existing notes keep their keys and order
- **AND** canonical reload preserves the pasted data and matches live TypeScript XML and realtime and disk CSD for supported cases on native Rust and both WASM targets
- **AND** undo removes just those notes and redo restores the same identities and complete payloads without depending on the clipboard or an engine

#### Scenario: Refuse an unsafe phrase

- **WHEN** a request is stale, empty, malformed or contains a late invalid pitch, time, field, or template
- **THEN** the operation fails without consuming identities, changing the document, invalidating compilation or dropping redo
