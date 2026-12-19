# Edit one project effect atomically

## Why

The performance window and definition editor need to change a single insert without retargeting another instance called Gain. A failed definition or cancelled edit must leave saved content, bindings and sound intact.

## What Changes

- Expose an effect snapshot and a revision-bound edit by entry ID in `project/mixer`. Reuse typed BSB operations and the existing design checks. Validate draft text, style and port counts. Preserve UDOs, automation and bypass state.
- Provide the Rust and WASM project API and history adapter. Verify identity after moves, stale rejection, independent effects, atomic failure, no-op and save, undo and redo.
- Compare canonical XML and generated sound code for a real knob and definition with TypeScript on native and both WASM targets. Measure offline gain before and after the edit with blue-engine.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds Project effect editing.

## Impact

Portable document and bindings, existing GPUI project history and offline verification. No new XML, library, device or live-engine protocol.
