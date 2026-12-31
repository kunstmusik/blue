## Why

Opening a historical composition may encounter an assignment without a matching Mixer strip, or a strip whose assignment no longer exists. Automatically reconciling these on activation could delete effects or alter routing.

## What Changes

- Compare activation behavior in Java and Electron with Rust data loading.
- Check missing and unmatched channels, route and effects through XML reload and realtime and disk generation on native Rust and WASM.
- Record actual compatibility, exceptions and whether a further repair is warranted.

## Capabilities

### Modified Capabilities

- `project-xml` — Preservation of unmatched arrangement and mixer channels.

## Impact

Read-only compatibility analysis and regression tests for parsing, canonical reload and compilation. No automatic migration of user-authored Mixer data.
