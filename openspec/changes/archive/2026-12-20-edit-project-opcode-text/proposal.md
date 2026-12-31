## Why

Rust loads and compiles project user-defined opcodes (UDOs) but cannot edit their definitions. A project can overload an opcode name. Editing by name could corrupt the wrong definition.

## What Changes

- Expose the ordered project list with document-scoped identities and signatures.
- Let hosts replace code and comments atomically through typed history. Compare saved XML and generated CSD to Electron's data package.
- Retain all existing readers, embedded definitions and startup behavior. The desktop panel follows separately.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds overload-safe project UDO text operations to native Rust and WASM.

## Impact

Portable model, history, bindings, JS types and parity harnesses. GPUI classifies these edits for explicit replay. No change to XML vocabulary, engine protocol, external permissions or dependency licenses.
