# Phase 63 — Optional meter generation

## Why

A playback process needs real Csound meter channels and an unambiguous mapping from compiled channels to project strips. The current Rust playback projection lacks these bindings.

## What Changes

- Add opt-in RMS and sample-peak generation for metered playback and a typed binding map.
- Compare metered results with live TypeScript on native Rust, Node WASM and browser WASM. Keep ordinary and disk outputs stable.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` covers optional gated strip taps and playback meter bindings.

## Impact

Portable compiler, bindings, host compilation path and parity fixtures. Uses the routing and strip ordering established through Phase 62. Engine transport and UI follow separately. Use original work in the existing license scopes. No new dependencies or assets are planned.
