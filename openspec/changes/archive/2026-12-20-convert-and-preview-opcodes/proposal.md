## Why

A composer needs to change declaration style without rewriting input bindings manually and inspect the generated declaration without starting playback.

## What Changes

- Convert supported declarations in either direction and retain the authored overload key.
- Add the Style control and Test Opcode source preview to the UDO workspace.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers reversible UDO declaration conversion.
- `desktop-workbench` covers style selection and UDO source preview.

## Impact

Project operations on native Rust and WASM, JS consumers and GPUI. Existing XML and playback formats remain unchanged.
