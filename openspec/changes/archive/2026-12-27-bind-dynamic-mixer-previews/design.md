## Context

Electron's packages/blue-app/src/main/live-routing-reconciliation.ts builds control mappings only upon adoption. The Rust routing preview API is currently token-based for fixed Sends and disabled on dynamic passes.

## Decisions

1. Keep an opaque address for a stable owner, parameter and kind. Resolve the native slot or token and incarnation on the worker, against the same pass and accepted revision. Use immutable values rather than pointers into mutable project state.
2. Swap bindings only on confirmed graph adoption. A stale level, replaced Send, retired pass or delayed cancellation must not use a new address. No blind retry across ownership. The existing protocol can carry the entire target.
3. Preserve fixed compiled controls. Capture both stereo lanes during a preview and restore, including a removed and restored owner. Test stale handles without an audible device.

## UI scope

No visible change. Phase 270a adds a host operation and control identities. Desktop gestures and meters are separate increments.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
