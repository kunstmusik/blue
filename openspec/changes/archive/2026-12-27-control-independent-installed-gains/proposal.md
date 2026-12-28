## Why

Two copies of one manual gain belong to separate processors. The current singleton control cannot prove which copy received a drag or restore a pending preview while a sibling changes.

## What Changes

- Admit multiple independently bound single-knob gains in a qualified Master Post chain started empty.
- Match each installed owner, binding and authored baseline through changes, cancellation, bypass and history.
- Reconcile displaced previews and writes together. Keep stale, disabled and unsupported owners from taking over a port.

## Capabilities

### Modified Capabilities

- `host-execution` — Qualify and publish independent controls in the same ordered chain.

## Impact

The portable live projection, Rust host and desktop use the existing native batch protocol. No XML, JS contract, UI layout or additional execution permission changes.
