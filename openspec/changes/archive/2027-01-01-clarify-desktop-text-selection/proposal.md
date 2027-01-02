## Why

The selected Default Author text in Settings on macOS barely stands out from its field. Steven chose the Cobalt mockup for text selections throughout the Rust desktop.

## What Changes

Use the same opaque Cobalt background and white text for selected ranges in fields, multiline editors, source and Output. Keep existing focus, editing, copying, syntax outside the selection and non-text selection behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — distinguish selected text from the surrounding field and keep its characters legible.

## Impact

Desktop presentation and regression checks. No project, protocol or dependency changes.
