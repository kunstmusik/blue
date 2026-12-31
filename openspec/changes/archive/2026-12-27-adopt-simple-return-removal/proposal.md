## Why

[Phase 265](../../roadmap.md#dynamic-mixer-gesture-parity) verified Master fallback after reloading the saved project. During Play, a direct output and parallel Send can still feed a deleted return. This differs from [Electron's return removal](../../../specs/132-dynamic-mixer-routing/spec.md). A direct switch without checking the running state could also bypass a confirmed mute or replay an earlier refused edit.

## What Changes

- Adopt removal of one unprotected stateless return on an otherwise compatible routed Score. Redirect its incoming paths together at one audible boundary.
- Preserve the fixed native storage, old ownership protections and distinct authored identities. Undo can restore the same empty strip. A new same-name return cannot take it.
- Keep unsupported configurations on their last confirmed paths. Reject an unsafe attempt and never retry it silently during another edit.

## Capabilities

### Modified Capabilities

- `csd-generation` — qualify removal and validate the running base.
- `host-execution` — require a single smoothed transition on the same pass.
- `desktop-workbench` — coordinate removal with history and pending delivery.

## Impact

Portable route projection, desktop route queue, controlled host captures and capability evidence. No change to ordinary project serialization or the native routing protocol.
