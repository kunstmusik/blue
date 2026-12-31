## Why

The Rust adapter needs a matching generator for new wasm-bindgen output. Native storage, search and random byte dependencies need compatibility checks against existing projects and library databases.

## What Changes

- Pin wasm-bindgen and its matching CLI through the existing manifest-driven setup.
- Update rusqlite and getrandom in the native host. Qualify unicode-normalization against persisted keys and keep the existing pin on a lookup regression. Preserve typed errors, canonical XML and SQLite interoperability.

## Capabilities

No new or modified requirements. Existing compatibility contracts remain in force.

## Impact

Update the portable and desktop inventories, library notice sources, generated binding tool and native adapters.
