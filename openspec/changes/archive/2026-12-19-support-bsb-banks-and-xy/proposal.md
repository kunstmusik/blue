# Support BlueSynthBuilder slider banks and XY controllers

## Why

Electron exposes multi-value widgets that the Rust reader currently rejects. The editor needs the same parameter and replacement identities as the generated instrument.

## What Changes

- Implement typed horizontal and vertical bank and XY loading and canonical writing in the shared widget model, including legacy value conversion and identity checks.
- Expand each binding in CSD and synchronize parameter values using the existing resolution and automation contracts.
- Compare live TypeScript project and standalone cases, malformed shapes and generated code across native and WASM.

## Capabilities

### Modified Capabilities

- `project-xml` — Multi-value BlueSynthBuilder widgets.
- `csd-generation` — Multi-value BlueSynthBuilder replacements.

## Impact

The portable XML and CSD paths change before a desktop surface becomes available.
