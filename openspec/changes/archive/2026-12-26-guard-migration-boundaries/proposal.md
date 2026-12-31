## Why

A generated reference can stop advancing at the JavaScript integer boundary. Ambiguous historical references and unsupported time bases also need repeatable rejection checks.

## What Changes

Keep issued IDs as exact text. Allocate unoccupied generated IDs with a bounded integer cursor. Check project and reference boundaries without rescaling authored coordinates.

## Capabilities

### Modified Capabilities

- `project-xml` — Safe identity and numeric migration.

## Impact

Phase 225 affects the portable Score, Mixer and instrument readers, maintained Electron data reader and differential harness. Preserve release defaults, activation and permission boundaries.
