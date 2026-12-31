## Why

A project or exported SoundObject containing a Zak line or a frozen original fails before the composer can inspect or save it. Both have typed Electron XML formats.

## What Changes

- Preserve numbered Zak lines and the optional original embedded in a frozen object through project and standalone XML.
- Check the same input against live TypeScript, native Rust, Node WASM and Chromium WASM. Keep unsupported playback explicit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-xml` gains the two SoundObject formats, their validation and canonical reload.

## Impact

Portable score model, shared line XML and parity fixtures. No editor, new host permission, audio implementation, dependency or wire API change.
