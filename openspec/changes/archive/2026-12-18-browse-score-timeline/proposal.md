## Why

A composer opening a Blue project sees generated code and a flat list of editable scores. Phase 12 should make the composition visible in musical time and let the composer select an object in its layer.

## What Changes

- Expose a detached timeline view from the existing Rust document on native and WASM, including layer groups, sound objects, nested PolyObjects and stable GenericScore targets.
- Put a dockable Score view first in editable project windows. Show local beat positions, durations and nested layers. Keep the generated CSD available.
- Route object selection through the existing draft and history controls. Support local timeline magnification independently of app zoom.
- Indicate track audio counts and pattern sources. Detailed audio waveforms, pattern triggers, arrangement gestures and engine changes remain outside this slice.

## Capabilities

### Modified Capabilities

- `project-editing` gains a score timeline projection and navigation tied to real project edits.

## Impact

The Rust data crate, WASM bindings, JS consumer, parity checks and GPUI change together. No XML migration, project mutation type or script permission is added. Original GPL-3.0-or-later work under existing component terms, preserving the Blue data MIT notice.
